use crate::util::{Ctx, PLATFORM, join, mtime_ms, now_ms};
use regex_lite::Regex;
use serde::Serialize;
use std::fs;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HygieneItem {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub detail: String,
    pub age_days: Option<i64>,
    pub severity: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HygieneReport {
    pub items: Vec<HygieneItem>,
    pub startup_count: usize,
    pub toolchain_count: usize,
}

struct StartupItem {
    label: String,
    age_days: Option<i64>,
    target: Option<String>,
    exists: bool,
    note: String,
}

fn age_days(path: &str) -> Option<i64> {
    let meta = fs::metadata(path).ok()?;
    Some(((now_ms() - mtime_ms(&meta)) / 86_400_000.0).floor() as i64)
}

fn sorted_names(dir: &str) -> Option<Vec<(String, bool)>> {
    let mut names: Vec<(String, bool)> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.file_type().map(|t| t.is_dir()).unwrap_or(false)))
        .collect();
    names.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    Some(names)
}

fn stale_note(age: Option<i64>) -> String {
    match age {
        None => "không đọc được thời gian sửa".to_string(),
        Some(days) if days > 365 => format!("không chạm tới {} năm", days / 365),
        Some(days) if days > 90 => format!("không chạm tới {} tháng", days / 30),
        Some(_) => "còn mới".to_string(),
    }
}

fn pick(text: &str, pattern: &str) -> Option<String> {
    Regex::new(pattern).ok()?.captures(text)?.get(1).map(|m| m.as_str().to_string())
}

fn read_plist(path: &str) -> StartupItem {
    let file = path.rsplit('/').next().unwrap_or(path);
    let label = file.strip_suffix(".plist").unwrap_or(file).to_string();
    let (target, age) = match fs::read_to_string(path) {
        Ok(text) => (
            pick(&text, r"<key>Program</key>\s*<string>([^<]+)</string>")
                .or_else(|| pick(&text, r"<key>ProgramArguments</key>\s*<array>\s*<string>([^<]+)</string>")),
            age_days(path),
        ),
        Err(_) => (None, None),
    };
    let orphaned = target.as_deref().map(|t| !fs::metadata(t).map(|m| m.is_file()).unwrap_or(false)).unwrap_or(false);
    StartupItem {
        label,
        age_days: age,
        target,
        exists: !orphaned,
        note: if orphaned { "file đích đã bị xoá — có thể gỡ".to_string() } else { stale_note(age) },
    }
}

fn scan_plist_dir(dir: &str) -> Vec<StartupItem> {
    let Some(names) = sorted_names(dir) else { return Vec::new() };
    names.iter().filter(|(name, _)| name.ends_with(".plist")).map(|(name, _)| read_plist(&join(dir, name))).collect()
}

fn collect_startup(ctx: &Ctx) -> Vec<StartupItem> {
    if PLATFORM != "mac" {
        return Vec::new();
    }
    let mut items = scan_plist_dir(&join(&ctx.home, "Library/LaunchAgents"));
    items.extend(scan_plist_dir("/Library/LaunchAgents"));
    items.extend(scan_plist_dir("/Library/LaunchDaemons"));
    items
}

fn startup_to_hygiene(item: StartupItem) -> HygieneItem {
    let detail = if item.exists { item.note.clone() } else { format!("{} · {}", item.note, item.target.clone().unwrap_or_else(|| "null".to_string())) };
    HygieneItem {
        id: format!("plist:{}", item.label),
        kind: "startup".to_string(),
        label: item.label,
        detail,
        age_days: item.age_days,
        severity: if item.exists { "info" } else { "warn" }.to_string(),
    }
}

fn toolchain_roots(ctx: &Ctx) -> Vec<(&'static str, String)> {
    vec![
        ("node", join(&ctx.home, ".nvm/versions/node")),
        ("python", join(&ctx.home, ".pyenv/versions")),
        ("ruby", join(&ctx.home, ".rbenv/versions")),
        ("jdk", "/Library/Java/JavaVirtualMachines".to_string()),
    ]
}

fn inspect_toolchains(ctx: &Ctx) -> Vec<HygieneItem> {
    let mut out = Vec::new();
    for (id, base) in toolchain_roots(ctx) {
        let Some(names) = sorted_names(&base) else { continue };
        for (version, _) in names.into_iter().filter(|(_, is_dir)| *is_dir) {
            let age = age_days(&join(&base, &version));
            out.push(HygieneItem {
                id: format!("{id}:{version}"),
                kind: "toolchain".to_string(),
                label: format!("{id} {version}"),
                detail: base.clone(),
                age_days: age,
                severity: if age.map(|a| a > 365).unwrap_or(false) { "warn" } else { "info" }.to_string(),
            });
        }
    }
    out
}

pub fn inspect_system(ctx: &Ctx) -> HygieneReport {
    let startup = collect_startup(ctx);
    let startup_count = startup.len();
    let toolchains = inspect_toolchains(ctx);
    let toolchain_count = toolchains.len();
    let mut items: Vec<HygieneItem> = startup.into_iter().map(startup_to_hygiene).chain(toolchains).collect();
    items.sort_by(|a, b| b.age_days.unwrap_or(0).cmp(&a.age_days.unwrap_or(0)));
    HygieneReport { items, startup_count, toolchain_count }
}
