use crate::util::{atime_ms, disk_bytes, hardlink_identity, join, mtime_ms};
use std::collections::HashSet;
use std::fs;
use std::sync::{Condvar, Mutex};

const MAX_WORKERS: usize = 4;

pub struct FileStat {
    pub len: u64,
    pub mtime: f64,
    pub atime: f64,
    pub identity: Option<(u64, u64)>,
}

pub enum Item {
    Dir(String),
    File(FileStat),
}

pub type Lister = fn(&str, &mut dyn FnMut(Item));

pub struct Tree {
    pub bytes: u64,
    pub mtime: f64,
    pub atime: f64,
}

struct Queue {
    stack: Vec<String>,
    busy: usize,
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    traced: Mutex<HashSet<(u64, u64)>>,
}

pub fn walk_dir(root: &str, mtime: f64, atime: f64) -> Tree {
    walk_dir_with(root, mtime, atime, default_list)
}

#[cfg(target_os = "macos")]
pub fn default_list(dir: &str, emit: &mut dyn FnMut(Item)) {
    if !crate::bulk::list(dir, emit) {
        std_list(dir, emit);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn default_list(dir: &str, emit: &mut dyn FnMut(Item)) {
    std_list(dir, emit);
}

pub fn std_list(dir: &str, emit: &mut dyn FnMut(Item)) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.filter_map(Result::ok) {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            emit(Item::Dir(join(dir, &entry.file_name().to_string_lossy())));
        } else if kind.is_file() {
            let Ok(meta) = entry.metadata() else { continue };
            emit(Item::File(FileStat {
                len: disk_bytes(&meta),
                mtime: mtime_ms(&meta),
                atime: atime_ms(&meta),
                identity: hardlink_identity(&meta),
            }));
        }
    }
}

pub fn walk_dir_with(root: &str, mtime: f64, atime: f64, lister: Lister) -> Tree {
    let shared = Shared {
        queue: Mutex::new(Queue { stack: vec![root.to_string()], busy: 0 }),
        wake: Condvar::new(),
        traced: Mutex::new(HashSet::new()),
    };
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, MAX_WORKERS);
    let mut tree = Tree { bytes: 0, mtime, atime };
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers).map(|_| scope.spawn(|| worker(&shared, lister))).collect();
        for handle in handles {
            if let Ok((bytes, newest_m, newest_a)) = handle.join() {
                tree.bytes += bytes;
                tree.mtime = tree.mtime.max(newest_m);
                tree.atime = tree.atime.max(newest_a);
            }
        }
    });
    tree
}

fn next_dir(shared: &Shared) -> Option<String> {
    let mut queue = shared.queue.lock().unwrap_or_else(|p| p.into_inner());
    loop {
        if let Some(dir) = queue.stack.pop() {
            queue.busy += 1;
            return Some(dir);
        }
        if queue.busy == 0 {
            shared.wake.notify_all();
            return None;
        }
        queue = shared.wake.wait(queue).unwrap_or_else(|p| p.into_inner());
    }
}

fn worker(shared: &Shared, lister: Lister) -> (u64, f64, f64) {
    let (mut bytes, mut mtime, mut atime) = (0u64, 0.0f64, 0.0f64);
    while let Some(dir) = next_dir(shared) {
        let mut children: Vec<String> = Vec::new();
        lister(&dir, &mut |item| match item {
            Item::Dir(path) => children.push(path),
            Item::File(file) => {
                if let Some(identity) = file.identity {
                    if !shared.traced.lock().unwrap_or_else(|p| p.into_inner()).insert(identity) {
                        return;
                    }
                }
                bytes += file.len;
                mtime = mtime.max(file.mtime);
                atime = atime.max(file.atime);
            }
        });
        let mut queue = shared.queue.lock().unwrap_or_else(|p| p.into_inner());
        queue.busy -= 1;
        let woke = !children.is_empty() || (queue.busy == 0 && queue.stack.is_empty());
        queue.stack.extend(children);
        drop(queue);
        if woke {
            shared.wake.notify_all();
        }
    }
    (bytes, mtime, atime)
}
