use std::fs::Metadata;
use std::io;
use std::path::MAIN_SEPARATOR;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub const PLATFORM: &str = if cfg!(target_os = "macos") {
    "mac"
} else if cfg!(windows) {
    "win"
} else {
    "linux"
};

pub const SEP: char = MAIN_SEPARATOR;

#[derive(Clone, Debug)]
pub struct Ctx {
    pub home: String,
    pub xdg_config_home: Option<String>,
}

impl Ctx {
    pub fn from_env() -> Ctx {
        let home = std::env::var("HOME")
            .ok()
            .filter(|value| !value.is_empty())
            .or_else(|| std::env::var("USERPROFILE").ok().filter(|value| !value.is_empty()))
            .unwrap_or_else(|| "/".to_string());
        Ctx { home, xdg_config_home: std::env::var("XDG_CONFIG_HOME").ok() }
    }
}

pub struct Run {
    pub code: i32,
    pub out: String,
}

pub fn exec(cmd: &str, args: &[&str]) -> Run {
    match Command::new(cmd).args(args).stdin(std::process::Stdio::null()).output() {
        Ok(output) => Run {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
        },
        Err(_) => Run { code: -1, out: String::new() },
    }
}

pub fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

#[cfg(unix)]
pub fn mtime_ms(meta: &Metadata) -> f64 {
    use std::os::unix::fs::MetadataExt;
    meta.mtime() as f64 * 1e3 + meta.mtime_nsec() as f64 / 1e6
}

#[cfg(unix)]
pub fn atime_ms(meta: &Metadata) -> f64 {
    use std::os::unix::fs::MetadataExt;
    meta.atime() as f64 * 1e3 + meta.atime_nsec() as f64 / 1e6
}

#[cfg(unix)]
pub fn hardlink_identity(meta: &Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    if meta.nlink() > 1 { Some((meta.dev(), meta.ino())) } else { None }
}

#[cfg(not(unix))]
pub fn mtime_ms(meta: &Metadata) -> f64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1e3)
        .unwrap_or(0.0)
}

#[cfg(not(unix))]
pub fn atime_ms(meta: &Metadata) -> f64 {
    meta.accessed()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1e3)
        .unwrap_or(0.0)
}

#[cfg(not(unix))]
pub fn hardlink_identity(_meta: &Metadata) -> Option<(u64, u64)> {
    None
}

#[cfg(unix)]
pub fn errno_code(err: &io::Error) -> String {
    let name = match err.raw_os_error() {
        Some(code) if code == libc::ENOENT => "ENOENT",
        Some(code) if code == libc::EACCES => "EACCES",
        Some(code) if code == libc::EPERM => "EPERM",
        Some(code) if code == libc::EBUSY => "EBUSY",
        Some(code) if code == libc::ENOTEMPTY => "ENOTEMPTY",
        Some(code) if code == libc::ENOTDIR => "ENOTDIR",
        Some(code) if code == libc::ELOOP => "ELOOP",
        Some(code) if code == libc::EROFS => "EROFS",
        Some(code) if code == libc::EIO => "EIO",
        Some(code) if code == libc::EISDIR => "EISDIR",
        Some(code) if code == libc::EMFILE => "EMFILE",
        Some(code) if code == libc::EXDEV => "EXDEV",
        Some(code) if code == libc::EEXIST => "EEXIST",
        Some(code) if code == libc::ENOTSUP => "ENOTSUP",
        _ => "EUNKNOWN",
    };
    name.to_string()
}

#[cfg(not(unix))]
pub fn errno_code(err: &io::Error) -> String {
    match err.kind() {
        io::ErrorKind::NotFound => "ENOENT",
        io::ErrorKind::PermissionDenied => "EPERM",
        _ => "EUNKNOWN",
    }
    .to_string()
}

pub fn split_segments(text: &str) -> Vec<String> {
    text.split(|c| c == '/' || (cfg!(windows) && c == '\\'))
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn has_drive(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

pub fn is_absolute(path: &str) -> bool {
    path.starts_with('/') || (cfg!(windows) && (has_drive(path) || path.starts_with('\\')))
}

pub fn resolve(path: &str) -> String {
    let cwd = std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| "/".into());
    let joined = if is_absolute(path) { path.to_string() } else { format!("{cwd}{SEP}{path}") };
    let text = if cfg!(windows) { joined.replace('\\', "/") } else { joined };
    let (prefix, rest) = if cfg!(windows) && has_drive(&text) { (text[..2].to_string(), &text[2..]) } else { (String::new(), text.as_str()) };
    let mut stack: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    let body = stack.join(&SEP.to_string());
    if prefix.is_empty() {
        format!("{SEP}{body}")
    } else {
        format!("{prefix}{SEP}{body}")
    }
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with(SEP) || dir.ends_with('/') { format!("{dir}{name}") } else { format!("{dir}{SEP}{name}") }
}

pub fn basename(path: &str) -> String {
    let trimmed = path.trim_end_matches(|c| c == '/' || (cfg!(windows) && c == '\\'));
    trimmed.rsplit(|c| c == '/' || (cfg!(windows) && c == '\\')).next().unwrap_or("").to_string()
}

pub fn dirname(path: &str) -> String {
    let trimmed = path.trim_end_matches(|c| c == '/' || (cfg!(windows) && c == '\\'));
    if trimmed.is_empty() && path.starts_with('/') {
        return "/".to_string();
    }
    match trimmed.rfind(|c| c == '/' || (cfg!(windows) && c == '\\')) {
        Some(0) => "/".to_string(),
        Some(at) => trimmed[..at].to_string(),
        None => ".".to_string(),
    }
}

pub fn path_root(path: &str) -> String {
    if cfg!(windows) && has_drive(path) { format!("{}{SEP}", &path[..2]) } else { "/".to_string() }
}

pub fn realpath(path: &str) -> io::Result<String> {
    let real = std::fs::canonicalize(path)?.to_string_lossy().into_owned();
    Ok(real.strip_prefix("\\\\?\\").map(str::to_string).unwrap_or(real))
}

pub fn is_not_found(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::NotFound
}

pub fn exists(path: &str) -> bool {
    std::fs::read_dir(path).is_ok() || std::fs::metadata(path).map(|meta| meta.is_file()).unwrap_or(false)
}

pub fn js_fixed(value: f64, digits: usize) -> String {
    format!("{value:.digits$}")
}

/// Bytes the file occupies on disk: `st_blocks` in 512-byte units, which is what deleting it frees
/// (sparse and APFS-compressed files are smaller than their length, small files round up to a block).
/// Windows has no block count, and a symlink keeps its length because APFS stores short targets
/// inline with zero blocks.
pub fn disk_bytes(meta: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        if meta.file_type().is_symlink() {
            return meta.len();
        }
        use std::os::unix::fs::MetadataExt;
        meta.blocks() * 512
    }
    #[cfg(not(unix))]
    {
        meta.len()
    }
}
