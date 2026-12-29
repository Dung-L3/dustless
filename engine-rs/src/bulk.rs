use crate::util::join;
use crate::walk::{FileStat, Item};
use std::cell::RefCell;
use std::ffi::CString;
use std::os::raw::c_void;

const BUF_BYTES: usize = 256 * 1024;
const VREG: u32 = 1;
const VDIR: u32 = 2;

thread_local! {
    static BUF: RefCell<Vec<u8>> = RefCell::new(vec![0u8; BUF_BYTES]);
}

struct Cursor<'a> {
    buf: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn take<T: Copy>(&mut self) -> Option<T> {
        let end = self.at.checked_add(std::mem::size_of::<T>())?;
        if end > self.buf.len() {
            return None;
        }
        let value = unsafe { std::ptr::read_unaligned(self.buf.as_ptr().add(self.at) as *const T) };
        self.at = end;
        Some(value)
    }
}

struct Row<'a> {
    name: &'a [u8],
    kind: u32,
    stat: Option<FileStat>,
}

fn millis(sec: i64, nsec: i64) -> f64 {
    sec as f64 * 1e3 + nsec as f64 / 1e6
}

fn parse(entry: &[u8]) -> Option<Row<'_>> {
    let mut cursor = Cursor { buf: entry, at: 4 };
    let set: libc::attribute_set_t = cursor.take()?;
    let common = set.commonattr;
    if common & libc::ATTR_CMN_NAME == 0 || common & libc::ATTR_CMN_OBJTYPE == 0 {
        return None;
    }
    let name_at = cursor.at;
    let name_ref: libc::attrreference_t = cursor.take()?;
    let from = name_at.checked_add_signed(name_ref.attr_dataoffset as isize)?;
    let raw = entry.get(from..from.checked_add(name_ref.attr_length as usize)?)?;
    let name = raw.split(|byte| *byte == 0).next().unwrap_or(raw);
    let dev: Option<u32> = if common & libc::ATTR_CMN_DEVID != 0 { Some(cursor.take()?) } else { None };
    let kind: u32 = cursor.take()?;
    let mtime: Option<libc::timespec> = if common & libc::ATTR_CMN_MODTIME != 0 { Some(cursor.take()?) } else { None };
    let atime: Option<libc::timespec> = if common & libc::ATTR_CMN_ACCTIME != 0 { Some(cursor.take()?) } else { None };
    let id: Option<u64> = if common & libc::ATTR_CMN_FILEID != 0 { Some(cursor.take()?) } else { None };
    let links: Option<u32> = if set.fileattr & libc::ATTR_FILE_LINKCOUNT != 0 { Some(cursor.take()?) } else { None };
    let len: Option<i64> = if set.fileattr & libc::ATTR_FILE_ALLOCSIZE != 0 { Some(cursor.take()?) } else { None };
    let stat = match (dev, mtime, atime, id, links, len) {
        (Some(dev), Some(mtime), Some(atime), Some(id), Some(links), Some(len)) => Some(FileStat {
            len: len.max(0) as u64,
            mtime: millis(mtime.tv_sec as i64, mtime.tv_nsec as i64),
            atime: millis(atime.tv_sec as i64, atime.tv_nsec as i64),
            identity: if links > 1 { Some((dev as u64, id)) } else { None },
        }),
        _ => None,
    };
    Some(Row { name, kind, stat })
}

fn lstat_at(fd: i32, name: &[u8]) -> Option<FileStat> {
    let cname = CString::new(name).ok()?;
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstatat(fd, cname.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } != 0 {
        return None;
    }
    Some(FileStat {
        len: (st.st_blocks.max(0) as u64) * 512,
        mtime: millis(st.st_mtime as i64, st.st_mtime_nsec as i64),
        atime: millis(st.st_atime as i64, st.st_atime_nsec as i64),
        identity: if st.st_nlink > 1 { Some((st.st_dev as u32 as u64, st.st_ino)) } else { None },
    })
}

pub fn list(dir: &str, emit: &mut dyn FnMut(Item)) -> bool {
    let Ok(cdir) = CString::new(dir) else { return true };
    let fd = unsafe { libc::open(cdir.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
    if fd < 0 {
        return true;
    }
    let mut request = libc::attrlist {
        bitmapcount: libc::ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: libc::ATTR_CMN_RETURNED_ATTRS
            | libc::ATTR_CMN_NAME
            | libc::ATTR_CMN_DEVID
            | libc::ATTR_CMN_OBJTYPE
            | libc::ATTR_CMN_MODTIME
            | libc::ATTR_CMN_ACCTIME
            | libc::ATTR_CMN_FILEID,
        volattr: 0,
        dirattr: 0,
        fileattr: libc::ATTR_FILE_LINKCOUNT | libc::ATTR_FILE_ALLOCSIZE,
        forkattr: 0,
    };
    let handled = BUF.with(|cell| {
        let mut buf = cell.borrow_mut();
        let mut first = true;
        loop {
            let count = unsafe {
                libc::getattrlistbulk(fd, &mut request as *mut libc::attrlist as *mut c_void, buf.as_mut_ptr() as *mut c_void, buf.len(), 0)
            };
            if count < 0 {
                return !first;
            }
            if count == 0 {
                return true;
            }
            first = false;
            let mut at = 0usize;
            for _ in 0..count {
                let Some(head) = buf.get(at..at + 4) else { break };
                let size = u32::from_ne_bytes([head[0], head[1], head[2], head[3]]) as usize;
                let Some(entry) = buf.get(at..at + size) else { break };
                at += size.max(4);
                let Some(row) = parse(entry) else { continue };
                if row.kind == VDIR {
                    emit(Item::Dir(join(dir, &String::from_utf8_lossy(row.name))));
                } else if row.kind == VREG {
                    if let Some(stat) = row.stat.or_else(|| lstat_at(fd, row.name)) {
                        emit(Item::File(stat));
                    }
                }
            }
        }
    });
    unsafe { libc::close(fd) };
    handled
}
