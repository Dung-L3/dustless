use crate::util::{Ctx, SEP, is_not_found, path_root, realpath, resolve, split_segments, dirname};
use regex_lite::Regex;
use std::sync::LazyLock;

const RED_SOURCES: [&str; 28] = [
    "Keychains?",
    "/Mail(\\.v2)?/",
    "Mail(\\.v2)?$",
    "iCloud",
    "CloudStorage(/|$)",
    "-wal$",
    "-shm$",
    "Preferences$",
    "\\.git(/|$)",
    "Documents",
    "Desktop",
    "Pictures",
    "Movies",
    "Music",
    "Contacts",
    "Reminders",
    "Calendar",
    "Finance",
    "Passes",
    "Keynotes",
    "Messages",
    "Application Support/com\\.apple\\.",
    "Containers/com\\.apple\\.",
    "Mobile Documents(/|$)",
    "com~apple~CloudDocs(/|$)",
    "\\.Trash(/|$)",
    "com\\.apple\\.TimeMachine\\.localsnapshots",
    // anchored at a home directory: secrets and Apple app data that no substring above catches (DECISIONS 213)
    "^([a-z]:)?/(Users|home)/[^/]+/(\\.ssh|\\.gnupg|\\.aws|\\.azure|\\.kube|\\.docker|\\.netrc|\\.password-store|\\.config/(gcloud|gh)|Library/(Accounts|Cookies|Safari|Group Containers/group\\.com\\.apple\\.[^/]*))(/|$)",
];

static RED: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    RED_SOURCES
        .iter()
        .map(|source| Regex::new(&format!("(?i){source}")).expect("red pattern compiles"))
        .collect()
});

const SYSTEM_ROOTS: [&str; 6] = ["/System", "/usr", "/bin", "/sbin", "/Library", "/Applications"];

pub fn fold_case(path: &str) -> String {
    if cfg!(windows) || cfg!(target_os = "macos") { path.to_lowercase() } else { path.to_string() }
}

fn normalize_separators(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut last_sep = false;
    for ch in path.chars() {
        if ch == '/' || ch == '\\' {
            if !last_sep {
                out.push('/');
            }
            last_sep = true;
        } else {
            out.push(ch);
            last_sep = false;
        }
    }
    while out.ends_with('/') {
        out.pop();
    }
    out
}

pub fn is_red(path: &str) -> bool {
    let normalized = normalize_separators(path);
    RED.iter().any(|re| re.is_match(&normalized))
}

pub fn is_red_real(path: &str) -> bool {
    if is_red(path) {
        return true;
    }
    match realpath(path) {
        Ok(real) => is_red(&real),
        Err(err) => !is_not_found(&err),
    }
}

fn system_root_held(path: &str) -> bool {
    let folded = fold_case(path);
    SYSTEM_ROOTS.iter().any(|root| {
        let probe = fold_case(root);
        folded == probe || folded.starts_with(&format!("{probe}/"))
    })
}

fn another_user_home(ctx: &Ctx, path: &str) -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let segments = split_segments(path);
    if segments.len() < 2 || segments[0].to_lowercase() != "users" {
        return false;
    }
    let home = split_segments(&resolve(&ctx.home));
    match home.get(1) {
        Some(own) => segments[1].to_lowercase() != own.to_lowercase(),
        None => false,
    }
}

pub fn protected_prefix(ctx: &Ctx, path: &str) -> Option<&'static str> {
    if cfg!(windows) {
        return None;
    }
    if system_root_held(path) {
        return Some("phạm vi rule nằm dưới thư mục hệ thống");
    }
    if another_user_home(ctx, path) {
        return Some("phạm vi rule thuộc thư mục của một người dùng khác");
    }
    None
}

fn canonical_real(path: &str) -> String {
    let mac = if cfg!(target_os = "macos") { strip_private(path) } else { path.to_string() };
    if cfg!(windows) { mac.to_lowercase() } else { mac }
}

fn strip_private(path: &str) -> String {
    for name in ["var", "tmp", "etc"] {
        let prefix = format!("/private/{name}");
        if let Some(rest) = path.strip_prefix(&prefix) {
            if rest.is_empty() || rest.starts_with('/') {
                return format!("/{name}{rest}");
            }
        }
    }
    path.to_string()
}

fn home_real(ctx: &Ctx) -> String {
    realpath(&ctx.home).unwrap_or_else(|_| ctx.home.clone())
}

fn with_sep(path: &str) -> String {
    if path.ends_with(SEP) { path.to_string() } else { format!("{path}{SEP}") }
}

fn is_protected_real(ctx: &Ctx, real: &str) -> bool {
    let target = fold_case(&canonical_real(real));
    let home = fold_case(&canonical_real(&home_real(ctx)));
    if target == fold_case(&path_root(&target)) {
        return true;
    }
    if protected_prefix(ctx, real).is_some() {
        return true;
    }
    target == home || home.starts_with(&with_sep(&target))
}

pub fn is_home_or_ancestor(ctx: &Ctx, path: &str) -> bool {
    let target = fold_case(&resolve(path));
    let home = fold_case(&resolve(&ctx.home));
    target == home || home.starts_with(&with_sep(&target))
}

pub fn is_protected_path(ctx: &Ctx, path: &str) -> bool {
    let full = resolve(path);
    let real = realpath(&full).unwrap_or(full);
    is_protected_real(ctx, &real)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Red,
    Unresolvable,
    Protected,
    Symlinked,
    Changed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RealGuard {
    Real(String),
    Refused(Refusal),
}

fn goes_through_symlink(full: &str, real: &str) -> bool {
    match std::fs::symlink_metadata(full) {
        Ok(meta) if meta.file_type().is_symlink() => false,
        Ok(_) => canonical_real(real) != canonical_real(full),
        Err(_) => false,
    }
}

pub fn real_guard(ctx: &Ctx, path: &str) -> RealGuard {
    let full = resolve(path);
    if is_red(&full) {
        return RealGuard::Refused(Refusal::Red);
    }
    let real = match realpath(&full) {
        Ok(real) => real,
        Err(err) => {
            if !is_not_found(&err) {
                return RealGuard::Refused(Refusal::Unresolvable);
            }
            let parent = dirname(&full);
            match realpath(&parent) {
                Ok(real_parent) => {
                    if is_red(&real_parent) {
                        return RealGuard::Refused(Refusal::Red);
                    }
                    if canonical_real(&real_parent) != canonical_real(&parent) {
                        return RealGuard::Refused(Refusal::Symlinked);
                    }
                }
                Err(err) => {
                    if !is_not_found(&err) {
                        return RealGuard::Refused(Refusal::Unresolvable);
                    }
                    match std::fs::symlink_metadata(&parent) {
                        Ok(meta) if meta.file_type().is_symlink() => return RealGuard::Refused(Refusal::Symlinked),
                        Ok(_) => {}
                        Err(_) => return RealGuard::Refused(Refusal::Unresolvable),
                    }
                }
            }
            return RealGuard::Real(full);
        }
    };
    if is_red(&real) {
        return RealGuard::Refused(Refusal::Red);
    }
    if is_protected_real(ctx, &real) {
        return RealGuard::Refused(Refusal::Protected);
    }
    if goes_through_symlink(&full, &real) {
        return RealGuard::Refused(Refusal::Symlinked);
    }
    RealGuard::Real(real)
}

pub fn refusal_code(reason: Refusal) -> &'static str {
    match reason {
        Refusal::Red => "red_list",
        Refusal::Unresolvable => "unresolvable",
        Refusal::Protected => "protected",
        Refusal::Symlinked => "symlink",
        Refusal::Changed => "changed",
    }
}
