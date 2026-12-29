use crate::collate::locale_compare;
use crate::util::{SEP, disk_bytes, exec, join, resolve};
use regex_lite::Regex;
use serde::Serialize;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

const RELATED_TEMPLATES: [(&str, &str, &str); 12] = [
    ("Library/Application Support/{id}", "app-support", "user-data"),
    ("Library/Caches/{id}", "caches", "cache"),
    ("Library/Preferences/{id}.plist", "preferences", "config"),
    ("Library/Logs/{id}", "logs", "diagnostic"),
    ("Library/Saved Application State/{id}.savedState", "saved-state", "diagnostic"),
    ("Library/Containers/{id}", "container", "user-data"),
    ("Library/Group Containers/{id}", "group-container", "integration"),
    ("Library/WebKit/{id}", "webkit", "cache"),
    ("Library/HTTPStorages/{id}", "http-storage", "cache"),
    ("Library/Application Scripts/{id}", "app-scripts", "integration"),
    ("Library/LaunchAgents/{id}.plist", "launch-agent", "integration"),
    ("Library/Cookies/{id}.binarycookies", "cookies", "config"),
];

const DENY_PATHS: [&str; 7] = ["/", "/System", "/usr", "/bin", "/sbin", "/Library", "/Applications"];
const HOME_DENY: [&str; 7] = [
    "Library",
    "Library/Application Support",
    "Library/Caches",
    "Library/Preferences",
    "Library/Containers",
    "Library/Group Containers",
    "Library/Logs",
];
const BOUNDED_LIMIT: usize = 20_000;
const MAX_WORKERS: usize = 8;

static KEY_VALUE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<key>\s*([^<]+?)\s*</key>\s*<string>([^<]*)</string>").expect("plist pattern compiles"));

#[derive(Clone, Debug, Serialize)]
pub struct RelatedItem {
    pub path: String,
    pub kind: &'static str,
    pub category: &'static str,
    pub bytes: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub bundle_id: String,
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub related_paths: Vec<String>,
    pub related: Vec<RelatedItem>,
    pub protected: bool,
}

pub struct BundleInfo {
    pub bundle_id: String,
    pub name: String,
}

pub fn expand_home(path: &str, home: &str) -> String {
    if path == "~" || path.starts_with("~/") || path.starts_with("~\\") { format!("{home}{}", &path[1..]) } else { path.to_string() }
}

pub fn is_under(path: &str, parent: &str) -> bool {
    let resolved = resolve(path);
    let base = resolve(parent);
    resolved == base || resolved.starts_with(&format!("{base}{SEP}"))
}

fn relative_within(parent: &str, path: &str) -> String {
    let base = resolve(parent);
    resolve(path).strip_prefix(&base).unwrap_or("").trim_start_matches(SEP).to_string()
}

pub fn default_app_dirs(home: &str) -> Vec<String> {
    vec!["/Applications".to_string(), expand_home("~/Applications", home)]
}

pub fn scoped_app_dirs(home: &str, requested: Option<&[String]>) -> Vec<String> {
    let defaults = default_app_dirs(home);
    let Some(requested) = requested else { return defaults };
    requested
        .iter()
        .map(|dir| resolve(&expand_home(dir, home)))
        .filter(|expanded| defaults.iter().any(|fallback| is_under(expanded, fallback)))
        .collect()
}

pub fn home_app_dirs(home: &str) -> Vec<String> {
    let resolved_home = resolve(home);
    default_app_dirs(home).into_iter().filter(|dir| is_under(dir, &resolved_home)).collect()
}

pub fn is_safe_bundle_id(id: &str) -> bool {
    if id.is_empty() || id == "." || id.contains('/') || id.contains('\\') || id.contains("..") {
        return false;
    }
    !id.chars().any(|ch| ch <= '\u{1f}' || ch == '\u{7f}')
}

pub fn derive_related(home: &str, bundle_id: &str) -> Vec<RelatedItem> {
    if !is_safe_bundle_id(bundle_id) {
        return Vec::new();
    }
    RELATED_TEMPLATES
        .iter()
        .map(|(template, kind, category)| RelatedItem {
            path: expand_home(&resolve(&format!("{home}/{}", template.replace("{id}", bundle_id))), home),
            kind,
            category,
            bytes: None,
        })
        .collect()
}

pub fn derive_related_paths(home: &str, bundle_id: &str) -> Vec<String> {
    derive_related(home, bundle_id).into_iter().map(|item| item.path).collect()
}

pub fn is_system_app(app_path: &str) -> bool {
    let resolved = resolve(app_path);
    resolved == "/System/Applications" || resolved.starts_with(&format!("/System/Applications{SEP}"))
}

pub fn is_allowed_app_dir(app_path: &str, app_dirs: &[String], home: &str) -> bool {
    for dir in app_dirs {
        let expanded = expand_home(dir, home);
        if is_under(app_path, &expanded) {
            return !relative_within(&expanded, app_path).contains(SEP);
        }
    }
    false
}

fn is_allowed_bundle(path: &str, home: &str) -> bool {
    [String::from("/Applications"), format!("{home}/Applications")].iter().any(|dir| {
        let expanded = expand_home(dir, home);
        if !is_under(path, &expanded) {
            return false;
        }
        let rel = relative_within(&expanded, path);
        !rel.contains(SEP) && rel.ends_with(".app")
    })
}

pub fn is_denied(path: &str, home: &str) -> bool {
    let resolved = resolve(path);
    let resolved_home = resolve(home);
    if is_allowed_bundle(&resolved, home) {
        return false;
    }
    if DENY_PATHS.iter().any(|deny| is_under(&resolved, deny)) {
        return true;
    }
    if HOME_DENY.iter().any(|deny| is_under(&resolved, &join(&resolved_home, deny))) {
        return true;
    }
    !is_under(&resolved, &resolved_home) && !is_under(&resolved, "/Applications") && !is_under(&resolved, &format!("{home}/Applications"))
}

pub fn dir_size(path: &str) -> u64 {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || meta.is_file() {
            return disk_bytes(&meta);
        }
    }
    walk_sizes(path, usize::MAX).unwrap_or(0)
}

fn bounded_dir_size(path: &str) -> Option<u64> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || meta.is_file() {
        return Some(disk_bytes(&meta));
    }
    walk_sizes(path, BOUNDED_LIMIT)
}

fn walk_sizes(root: &str, limit: usize) -> Option<u64> {
    let (mut total, mut seen) = (0u64, 0usize);
    let mut stack = vec![resolve(root)];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else { continue };
        for entry in entries {
            let Ok(entry) = entry else { break };
            seen += 1;
            if seen > limit {
                return None;
            }
            let Ok(kind) = entry.file_type() else { break };
            if kind.is_dir() {
                stack.push(join(&current, &entry.file_name().to_string_lossy()));
            } else {
                match entry.metadata() {
                    Ok(meta) => total += disk_bytes(&meta),
                    Err(_) => break,
                }
            }
        }
    }
    Some(total)
}

fn read_plist_xml(plist: &str) -> Option<String> {
    let bytes = fs::read(plist).ok()?;
    let xml = String::from_utf8_lossy(&bytes).into_owned();
    if !xml.starts_with("bplist") {
        return Some(xml);
    }
    if !cfg!(target_os = "macos") {
        return None;
    }
    let run = exec("/usr/bin/plutil", &["-convert", "xml1", "-o", "-", plist]);
    if run.code == 0 { Some(run.out) } else { None }
}

pub fn read_bundle_info(app_path: &str) -> Option<BundleInfo> {
    let xml = read_plist_xml(&join(&join(app_path, "Contents"), "Info.plist")).filter(|text| !text.is_empty())?;
    let (mut bundle_id, mut name, mut display) = (None, None, None);
    for caps in KEY_VALUE.captures_iter(&xml) {
        let value = caps[2].to_string();
        match &caps[1] {
            "CFBundleIdentifier" => bundle_id = Some(value),
            "CFBundleName" => name = Some(value),
            "CFBundleDisplayName" => display = Some(value),
            _ => {}
        }
    }
    let bundle_id = bundle_id.filter(|id| !id.is_empty())?;
    let name = display.or(name).unwrap_or_else(|| bundle_id.clone());
    Some(BundleInfo { bundle_id, name })
}

fn measure_related(home: &str, bundle_id: &str) -> Vec<RelatedItem> {
    derive_related(home, bundle_id)
        .into_iter()
        .filter_map(|mut item| {
            fs::metadata(&item.path).ok()?;
            let meta = fs::symlink_metadata(&item.path).ok()?;
            item.bytes = if meta.is_file() || meta.file_type().is_symlink() { Some(disk_bytes(&meta)) } else { bounded_dir_size(&item.path) };
            Some(item)
        })
        .collect()
}

fn describe(home: &str, app_path: &str) -> Option<AppInfo> {
    let info = read_bundle_info(app_path)?;
    let related = measure_related(home, &info.bundle_id);
    Some(AppInfo {
        protected: is_system_app(app_path) || info.bundle_id.starts_with("com.apple."),
        bundle_id: info.bundle_id,
        name: info.name,
        path: app_path.to_string(),
        bytes: dir_size(app_path),
        related_paths: related.iter().map(|item| item.path.clone()).collect(),
        related,
    })
}

fn bundles_in(dir: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".app"))
        .map(|name| join(dir, &name))
        .collect()
}

pub fn list_apps(home: &str, app_dirs: Option<&[String]>) -> Vec<AppInfo> {
    let paths: Vec<String> = scoped_app_dirs(home, app_dirs).iter().flat_map(|dir| bundles_in(dir)).collect();
    let slots: Mutex<Vec<Option<AppInfo>>> = Mutex::new(vec![None; paths.len()]);
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, MAX_WORKERS).min(paths.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::SeqCst);
                    let Some(path) = paths.get(at) else { return };
                    let app = describe(home, path);
                    slots.lock().unwrap_or_else(|poisoned| poisoned.into_inner())[at] = app;
                }
            });
        }
    });
    let mut apps: Vec<AppInfo> = slots.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner()).into_iter().flatten().collect();
    apps.sort_by(|a, b| locale_compare(&a.name, &b.name));
    apps
}
