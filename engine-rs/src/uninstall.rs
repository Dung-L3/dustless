use crate::apply::delete_tree;
use crate::apps::*;
use crate::guard::{RealGuard, real_guard, refusal_code};
use crate::types::Reason;
use crate::util::{Ctx, SEP, errno_code, join, resolve};
use serde::Serialize;
use std::fs;
use std::io;

const MAX_COLLISIONS: u32 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Trashed,
    Purged,
    Skipped,
    Failed,
}

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub path: String,
    pub status: Status,
    pub bytes: u64,
    pub detail: Option<Reason>,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub trashed: u64,
    pub purged: u64,
    pub skipped: u64,
    pub failed: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub outcomes: Vec<Outcome>,
    pub summary: Summary,
}

pub struct Removal {
    pub status: Status,
    pub bytes: u64,
    pub detail: Option<Reason>,
}

pub struct Options<'a> {
    pub app_path: String,
    pub bundle_id: Option<String>,
    pub related_paths: Vec<String>,
    pub confirm: bool,
    pub app_dirs: Option<Vec<String>>,
    pub purge: bool,
    pub trash_dir: Option<String>,
    pub before_delete: Option<&'a dyn Fn()>,
}

impl Options<'_> {
    pub fn new(app_path: &str) -> Self {
        Options {
            app_path: app_path.to_string(),
            bundle_id: None,
            related_paths: Vec::new(),
            confirm: false,
            app_dirs: None,
            purge: false,
            trash_dir: None,
            before_delete: None,
        }
    }
}

pub fn summarize(outcomes: Vec<Outcome>) -> Report {
    let mut summary = Summary::default();
    for outcome in &outcomes {
        match outcome.status {
            Status::Trashed => summary.trashed += 1,
            Status::Purged => summary.purged += 1,
            Status::Skipped => summary.skipped += 1,
            Status::Failed => summary.failed += 1,
        }
        if matches!(outcome.status, Status::Trashed | Status::Purged) {
            summary.total_bytes += outcome.bytes;
        }
    }
    Report { outcomes, summary }
}

pub fn refuse(path: &str, detail: Reason) -> Report {
    summarize(vec![Outcome { path: path.to_string(), status: Status::Failed, bytes: 0, detail: Some(detail) }])
}

fn failed(bytes: u64, detail: Reason) -> Removal {
    Removal { status: Status::Failed, bytes, detail: Some(detail) }
}

fn io_failure(bytes: u64, err: &io::Error) -> Removal {
    failed(bytes, Reason::with("io_error", &[("code", errno_code(err)), ("message", err.to_string())]))
}

fn recheck(ctx: &Ctx, source: &str, first: &str, hook: Option<&dyn Fn()>) -> Option<Reason> {
    if let Some(hook) = hook {
        hook();
    }
    match real_guard(ctx, source) {
        RealGuard::Refused(reason) => Some(Reason::new(refusal_code(reason))),
        RealGuard::Real(again) if again != first => Some(Reason::new("changed")),
        RealGuard::Real(_) => None,
    }
}

#[cfg(target_os = "macos")]
pub fn rename_excl(from: &str, to: &str) -> io::Result<()> {
    use std::ffi::CString;
    let from = CString::new(from).map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
    let to = CString::new(to).map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
    let rc = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    if rc == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(not(target_os = "macos"))]
pub fn rename_excl(_from: &str, _to: &str) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "exclusive rename is only available on macOS"))
}

fn rename_unique(source: &str, trash: &str, name: &str) -> io::Result<String> {
    for attempt in 0..MAX_COLLISIONS {
        let dest = join(trash, &if attempt == 0 { name.to_string() } else { format!("{name}.{attempt}") });
        match rename_excl(source, &dest) {
            Ok(()) => return Ok(dest),
            Err(err) if err.raw_os_error() == Some(libc::EEXIST) => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::from_raw_os_error(libc::EEXIST))
}

pub fn move_to_trash(ctx: &Ctx, src: &str, trash_dir: &str, hook: Option<&dyn Fn()>) -> Removal {
    let source = resolve(src);
    let first = match real_guard(ctx, &source) {
        RealGuard::Refused(reason) => return failed(0, Reason::new(refusal_code(reason))),
        RealGuard::Real(real) => real,
    };
    let bytes = dir_size(&source);
    let name = source.split(SEP).filter(|part| !part.is_empty()).next_back().unwrap_or("unknown").to_string();
    if let Err(err) = fs::create_dir_all(trash_dir) {
        return io_failure(bytes, &err);
    }
    if let Some(race) = recheck(ctx, &source, &first, hook) {
        return failed(bytes, race);
    }
    match rename_unique(&source, trash_dir, &name) {
        Ok(dest) => Removal { status: Status::Trashed, bytes, detail: Some(Reason::with("moved_to_trash", &[("path", dest)])) },
        Err(err) if err.raw_os_error() == Some(libc::EXDEV) => failed(
            bytes,
            Reason::with(
                "io_error",
                &[("code", "EXDEV".to_string()), ("message", "the Trash is on a different volume than this item; nothing was moved or copied".to_string())],
            ),
        ),
        Err(err) => io_failure(bytes, &err),
    }
}

pub fn purge_path(ctx: &Ctx, src: &str, hook: Option<&dyn Fn()>) -> Removal {
    let source = resolve(src);
    let first = match real_guard(ctx, &source) {
        RealGuard::Refused(reason) => return failed(0, Reason::new(refusal_code(reason))),
        RealGuard::Real(real) => real,
    };
    let bytes = dir_size(&source);
    if let Some(race) = recheck(ctx, &source, &first, hook) {
        return failed(bytes, race);
    }
    match delete_tree(&source) {
        Ok(()) => Removal { status: Status::Purged, bytes, detail: Some(Reason::new("purged")) },
        Err(err) => io_failure(bytes, &err),
    }
}

fn present(path: &str) -> bool {
    fs::metadata(path).is_ok()
}

fn validate_related(home: &str, bundle_id: &str, related: &[String]) -> Result<Vec<String>, Report> {
    let expected: Vec<String> = derive_related_paths(home, bundle_id).iter().map(|path| resolve(path)).collect();
    let resolved: Vec<String> = related.iter().map(|path| resolve(path)).collect();
    for path in &resolved {
        if !is_under(path, home) || *path == resolve(home) {
            return Err(refuse(path, Reason::new("leftover_escapes_home")));
        }
        if !expected.contains(path) {
            return Err(refuse(path, Reason::new("not_a_leftover")));
        }
    }
    Ok(resolved)
}

fn remove_all(ctx: &Ctx, paths: &[String], opts: &Options) -> Vec<Outcome> {
    let trash = match &opts.trash_dir {
        Some(dir) => expand_home(dir, &ctx.home),
        None => join(&ctx.home, ".Trash"),
    };
    paths
        .iter()
        .map(|path| {
            if !present(path) {
                return Outcome { path: path.clone(), status: Status::Skipped, bytes: 0, detail: Some(Reason::new("not_found")) };
            }
            let result = if opts.purge { purge_path(ctx, path, opts.before_delete) } else { move_to_trash(ctx, path, &trash, opts.before_delete) };
            Outcome { path: path.clone(), status: result.status, bytes: result.bytes, detail: result.detail }
        })
        .collect()
}

fn app_gate(home: &str, opts: &Options, resolved: &str) -> Option<Report> {
    if !resolved.ends_with(".app") {
        return Some(refuse(&opts.app_path, Reason::new("not_an_app")));
    }
    if is_system_app(resolved) {
        return Some(refuse(&opts.app_path, Reason::new("system_app")));
    }
    let dirs = scoped_app_dirs(home, opts.app_dirs.as_deref());
    if !is_allowed_app_dir(resolved, &dirs, home) {
        return Some(refuse(&opts.app_path, Reason::new("not_allowed_dir")));
    }
    if is_denied(resolved, home) {
        return Some(refuse(&opts.app_path, Reason::new("denied_path")));
    }
    None
}

pub fn uninstall(ctx: &Ctx, opts: &Options) -> Report {
    let home = ctx.home.as_str();
    if !opts.confirm {
        let denied = |path: &str| Outcome { path: path.to_string(), status: Status::Failed, bytes: 0, detail: Some(Reason::new("confirm_required")) };
        let mut outcomes = vec![denied(&opts.app_path)];
        outcomes.extend(opts.related_paths.iter().map(|path| denied(path)));
        return summarize(outcomes);
    }
    let resolved_app = resolve(&opts.app_path);
    if let Some(report) = app_gate(home, opts, &resolved_app) {
        return report;
    }
    let Some(info) = read_bundle_info(&resolved_app) else {
        return refuse(&opts.app_path, Reason::new("no_bundle_id"));
    };
    if !is_safe_bundle_id(&info.bundle_id) {
        return refuse(&opts.app_path, Reason::with("bad_bundle_id", &[("id", info.bundle_id)]));
    }
    if info.bundle_id.starts_with("com.apple.") {
        return refuse(&opts.app_path, Reason::new("system_app"));
    }
    let related = match validate_related(home, &info.bundle_id, &opts.related_paths) {
        Ok(related) => related,
        Err(report) => return report,
    };
    let mut all = vec![resolved_app];
    all.extend(related);
    summarize(remove_all(ctx, &all, opts))
}

pub fn uninstall_related(ctx: &Ctx, opts: &Options) -> Report {
    let home = ctx.home.as_str();
    let bundle_id = opts.bundle_id.clone().unwrap_or_default();
    if !opts.confirm {
        return refuse(&opts.app_path, Reason::new("confirm_required"));
    }
    if !is_safe_bundle_id(&bundle_id) {
        return refuse(&opts.app_path, Reason::with("bad_bundle_id", &[("id", bundle_id)]));
    }
    if bundle_id.starts_with("com.apple.") {
        return refuse(&opts.app_path, Reason::new("system_app"));
    }
    let resolved_app = resolve(&opts.app_path);
    if let Some(report) = app_gate(home, opts, &resolved_app) {
        return report;
    }
    if present(&resolved_app) {
        return refuse(&opts.app_path, Reason::new("target_changed"));
    }
    match validate_related(home, &bundle_id, &opts.related_paths) {
        Ok(related) => summarize(remove_all(ctx, &related, opts)),
        Err(report) => report,
    }
}
