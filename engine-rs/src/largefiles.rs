use crate::collate::locale_compare;
use crate::guard::{RealGuard, real_guard, refusal_code};
use crate::types::{Reason, ser_num};
use crate::uninstall::{Outcome, Report, Status, Summary, move_to_trash, refuse, summarize};
use crate::util::{Ctx, SEP, disk_bytes, join, mtime_ms, resolve};
use serde::Serialize;
use std::fs;
use std::sync::{Condvar, Mutex};

pub const MIB: u64 = 1024 * 1024;
pub const DEFAULT_MIN_SIZE: u64 = 200 * MIB;
pub const DEFAULT_LIMIT: usize = 50;
const SKIP_DIRS: [&str; 2] = [".git", ".Trash"];
const MAX_WALKERS: usize = 16;

#[derive(Clone, Debug, Serialize)]
pub struct LargeFile {
    pub path: String,
    pub size: u64,
    #[serde(serialize_with = "ser_num")]
    pub mtime: f64,
}

struct Queue {
    stack: Vec<String>,
    busy: usize,
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    found: Mutex<Vec<LargeFile>>,
    min_size: u64,
}

fn scanned_roots(ctx: &Ctx, roots: Option<&[String]>) -> Result<Vec<String>, String> {
    let home = resolve(&ctx.home);
    let mut list: Vec<String> = Vec::new();
    for root in roots.map(|r| r.iter().map(|p| resolve(p)).collect()).unwrap_or_else(|| vec![home.clone()]) {
        if !list.contains(&root) {
            list.push(root);
        }
    }
    for root in &list {
        if *root != home && !root.starts_with(&format!("{home}{SEP}")) {
            return Err(format!("refusing to walk {root}: only directories inside {home} are scanned"));
        }
    }
    Ok(list)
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

fn visit(shared: &Shared, dir: &str) -> (Vec<String>, Vec<LargeFile>) {
    let (mut children, mut hits) = (Vec::new(), Vec::new());
    let Ok(entries) = fs::read_dir(dir) else { return (children, hits) };
    for entry in entries.filter_map(Result::ok) {
        let Ok(kind) = entry.file_type() else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                children.push(join(dir, &name));
            }
        } else if kind.is_file() {
            if let Ok(meta) = entry.metadata() {
                if disk_bytes(&meta) >= shared.min_size {
                    hits.push(LargeFile { path: join(dir, &name), size: disk_bytes(&meta), mtime: mtime_ms(&meta) });
                }
            }
        }
    }
    (children, hits)
}

fn worker(shared: &Shared) {
    while let Some(dir) = next_dir(shared) {
        let (children, hits) = visit(shared, &dir);
        if !hits.is_empty() {
            shared.found.lock().unwrap_or_else(|p| p.into_inner()).extend(hits);
        }
        let mut queue = shared.queue.lock().unwrap_or_else(|p| p.into_inner());
        queue.busy -= 1;
        let woke = !children.is_empty() || (queue.busy == 0 && queue.stack.is_empty());
        queue.stack.extend(children);
        drop(queue);
        if woke {
            shared.wake.notify_all();
        }
    }
}

fn walk(root: &str, min_size: u64) -> Vec<LargeFile> {
    let shared = Shared {
        queue: Mutex::new(Queue { stack: vec![root.to_string()], busy: 0 }),
        wake: Condvar::new(),
        found: Mutex::new(Vec::new()),
        min_size,
    };
    let workers = std::thread::available_parallelism().map(|n| n.get() * 2).unwrap_or(2).clamp(2, MAX_WALKERS);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| worker(&shared));
        }
    });
    shared.found.into_inner().unwrap_or_else(|p| p.into_inner())
}

pub fn find_large_files(ctx: &Ctx, roots: Option<&[String]>, min_size: Option<u64>, limit: Option<usize>) -> Result<Vec<LargeFile>, String> {
    let min_size = min_size.unwrap_or(DEFAULT_MIN_SIZE);
    let mut found: Vec<LargeFile> = Vec::new();
    for root in scanned_roots(ctx, roots)? {
        found.extend(walk(&root, min_size));
    }
    found.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| locale_compare(&a.path, &b.path)));
    found.truncate(limit.unwrap_or(DEFAULT_LIMIT));
    Ok(found)
}

pub struct DeleteOptions<'a> {
    pub path: String,
    pub roots: Option<Vec<String>>,
    pub confirm: bool,
    pub trash_dir: Option<String>,
    pub before_delete: Option<&'a dyn Fn()>,
}

pub fn delete_large_file(ctx: &Ctx, opts: &DeleteOptions) -> Result<Report, String> {
    let target = resolve(&opts.path);
    let roots = scanned_roots(ctx, opts.roots.as_deref())?;
    if !roots.iter().any(|root| target == *root || target.starts_with(&format!("{root}{SEP}"))) {
        return Ok(refuse(&opts.path, Reason::new("outside_roots")));
    }
    if let RealGuard::Refused(reason) = real_guard(ctx, &target) {
        return Ok(refuse(&opts.path, Reason::new(refusal_code(reason))));
    }
    if !opts.confirm {
        return Ok(refuse(&opts.path, Reason::new("confirm_required")));
    }
    let Ok(meta) = fs::symlink_metadata(&target) else {
        return Ok(summarize(vec![Outcome { path: opts.path.clone(), status: Status::Skipped, bytes: 0, detail: Some(Reason::new("not_found")) }]));
    };
    if meta.file_type().is_symlink() {
        return Ok(refuse(&opts.path, Reason::new("symlink")));
    }
    if !meta.is_file() {
        return Ok(refuse(&opts.path, Reason::new("not_a_regular_file")));
    }
    let trash = opts.trash_dir.clone().unwrap_or_else(|| join(&ctx.home, ".Trash"));
    let moved = move_to_trash(ctx, &target, &trash, opts.before_delete);
    let ok = moved.status == Status::Trashed;
    let summary = Summary { trashed: u64::from(ok), purged: 0, skipped: 0, failed: u64::from(!ok), total_bytes: moved.bytes };
    Ok(Report { outcomes: vec![Outcome { path: target, status: moved.status, bytes: moved.bytes, detail: moved.detail }], summary })
}
