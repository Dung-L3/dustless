use crate::guard::is_red_real;
use crate::pattern::expand;
use crate::rules::{config_dir, load_rules};
use crate::util::{Ctx, SEP, exists, join, resolve};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreEntry {
    pub rule_id: String,
    pub path: String,
}

pub fn ignore_path(ctx: &Ctx) -> String {
    join(&config_dir(ctx), "ignore.json")
}

pub fn normalize_ignore_path(ctx: &Ctx, raw: &str) -> String {
    resolve(&expand(ctx, raw.trim()))
}

fn within(path: &str, root: &str) -> bool {
    path == root || path.starts_with(&if root.ends_with(SEP) { root.to_string() } else { format!("{root}{SEP}") })
}

pub fn is_ignored(entries: &[IgnoreEntry], rule_id: &str, path: &str) -> bool {
    let full = resolve(path);
    entries.iter().any(|entry| entry.rule_id == rule_id && within(&full, &entry.path))
}

fn malformed(file: &str) -> String {
    format!("{file}: phải là một mảng JSON các {{ruleId, path}} — sửa hoặc xóa file này")
}

pub fn load_ignores(ctx: &Ctx) -> Result<Vec<IgnoreEntry>, String> {
    let file = ignore_path(ctx);
    if !exists(&file) {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&file).map_err(|err| format!("{file}: {err}"))?;
    let parsed: Value = serde_json::from_str(&text).map_err(|err| format!("{file}: {err}"))?;
    let Value::Array(items) = parsed else { return Err(malformed(&file)) };
    items
        .iter()
        .map(|item| {
            let field = |key: &str| item.get(key).and_then(Value::as_str).filter(|value| !value.is_empty());
            match (field("ruleId"), field("path")) {
                (Some(rule_id), Some(path)) => Ok(IgnoreEntry { rule_id: rule_id.to_string(), path: normalize_ignore_path(ctx, path) }),
                _ => Err(malformed(&file)),
            }
        })
        .collect()
}

fn save(ctx: &Ctx, entries: &[IgnoreEntry]) -> Result<(), String> {
    let dir = config_dir(ctx);
    std::fs::create_dir_all(&dir).map_err(|err| format!("{dir}: {err}"))?;
    let file = ignore_path(ctx);
    let temp = format!("{file}.{}.tmp", std::process::id());
    let mut sorted = entries.to_vec();
    sorted.sort();
    let body = serde_json::to_string_pretty(&sorted).map_err(|err| err.to_string())?;
    std::fs::write(&temp, format!("{body}\n")).map_err(|err| format!("{temp}: {err}"))?;
    std::fs::rename(&temp, &file).map_err(|err| format!("{file}: {err}"))
}

pub fn path_refusal(ctx: &Ctx, path: &str) -> Option<String> {
    let home = resolve(&ctx.home);
    let prefix = if home.ends_with(SEP) { home } else { format!("{home}{SEP}") };
    if !path.starts_with(&prefix) {
        return Some(format!("đường dẫn phải nằm trong $HOME: {path}"));
    }
    if is_red_real(path) {
        return Some(format!("đường dẫn nằm trong danh sách đỏ: {path}"));
    }
    None
}

pub fn add_ignore(ctx: &Ctx, rule_id: &str, raw: &str) -> Result<(IgnoreEntry, bool), String> {
    if !load_rules(ctx, None)?.iter().any(|rule| rule.id == rule_id) {
        return Err(format!("không có rule \"{rule_id}\""));
    }
    let entry = IgnoreEntry { rule_id: rule_id.to_string(), path: normalize_ignore_path(ctx, raw) };
    if let Some(refusal) = path_refusal(ctx, &entry.path) {
        return Err(refusal);
    }
    let mut entries = load_ignores(ctx)?;
    if entries.contains(&entry) {
        return Ok((entry, false));
    }
    entries.push(entry.clone());
    save(ctx, &entries)?;
    Ok((entry, true))
}

pub fn remove_ignore(ctx: &Ctx, rule_id: &str, raw: &str) -> Result<(IgnoreEntry, bool), String> {
    let entry = IgnoreEntry { rule_id: rule_id.to_string(), path: normalize_ignore_path(ctx, raw) };
    let entries = load_ignores(ctx)?;
    let kept: Vec<IgnoreEntry> = entries.iter().filter(|other| **other != entry).cloned().collect();
    if kept.len() == entries.len() {
        return Ok((entry, false));
    }
    save(ctx, &kept)?;
    Ok((entry, true))
}
