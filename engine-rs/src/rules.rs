use crate::pattern::pattern_verdict;
use crate::types::Rule;
use crate::util::{Ctx, exists, is_absolute, join};
use serde_json::{Map, Value};

const BUNDLED: &str = include_str!("../../src/core/default-rules.yaml");
const PLATFORM_KEYS: [&str; 4] = ["all", "mac", "win", "linux"];
const TIERS: [&str; 2] = ["green", "yellow"];
const RECOVERY_LABELS: [&str; 2] = ["download", "rebuild"];
const VERIFY_NAMES: [&str; 3] = ["gradle_version_unused", "git_clean", "not_in_gitignore"];
const RULE_FIELDS: [&str; 12] = [
    "id",
    "tier",
    "desc",
    "paths",
    "match",
    "requireVerify",
    "minAgeDays",
    "nativeCommand",
    "recoveryLabel",
    "busyProcesses",
    "staleDays",
    "gitClean",
];

pub fn config_dir(ctx: &Ctx) -> String {
    let base = match &ctx.xdg_config_home {
        Some(xdg) if !xdg.is_empty() && is_absolute(xdg) => xdg.clone(),
        _ => join(&ctx.home, ".config"),
    };
    join(&base, "dustless")
}

pub fn user_rules_path(ctx: &Ctx) -> String {
    join(&config_dir(ctx), "rules.yaml")
}

pub fn load_rules(ctx: &Ctx, file: Option<&str>) -> Result<Vec<Rule>, String> {
    let bundled_raw = parse_yaml(BUNDLED, "default-rules.yaml")?;
    let bundled = normalize(bundled_raw, "default-rules.yaml", true)?;
    let source = file.map(str::to_string).unwrap_or_else(|| user_rules_path(ctx));
    if !exists(&source) {
        if file.is_some() {
            return Err(format!("không tìm thấy file rules: {source}"));
        }
        return Ok(bundled);
    }
    let text = std::fs::read_to_string(&source).map_err(|err| format!("{source}: {err}"))?;
    let custom = normalize(parse_yaml(&text, &source)?, &source, false)?;
    let mut merged: Vec<Rule> = bundled.into_iter().filter(|rule| !custom.iter().any(|other| other.id == rule.id)).collect();
    merged.extend(custom);
    Ok(merged)
}

fn parse_yaml(text: &str, file: &str) -> Result<Value, String> {
    serde_yaml::from_str::<Value>(text).map_err(|err| format!("{file}: {err}"))
}

fn normalize(raw: Value, file: &str, require_recovery: bool) -> Result<Vec<Rule>, String> {
    let Value::Array(items) = raw else {
        return Err(format!("{file}: rules phải là một YAML list"));
    };
    let mut broken: Vec<String> = Vec::new();
    let mut rules: Vec<Rule> = Vec::new();
    for item in items {
        let mut rule = match item {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        match schema_defect(&rule, require_recovery) {
            Some(problem) => {
                let id = rule.get("id").map(plain).unwrap_or_else(|| "<thiếu id>".to_string());
                broken.push(format!("{id}: {problem}"));
            }
            None => {
                integral(&mut rule, "minAgeDays");
                integral(&mut rule, "staleDays");
                match serde_json::from_value::<Rule>(Value::Object(rule.clone())) {
                    Ok(parsed) => rules.push(parsed),
                    Err(err) => broken.push(format!("{}: {err}", rule.get("id").map(plain).unwrap_or_default())),
                }
            }
        }
    }
    if !broken.is_empty() {
        return Err(format!("{file}: rule không hợp lệ\n  - {}", broken.join("\n  - ")));
    }
    let mut seen: Vec<String> = Vec::new();
    Ok(rules
        .into_iter()
        .filter(|rule| {
            if seen.contains(&rule.id) {
                false
            } else {
                seen.push(rule.id.clone());
                true
            }
        })
        .collect())
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn integral(rule: &mut Map<String, Value>, key: &str) {
    if let Some(Value::Number(number)) = rule.get(key) {
        if let Some(float) = number.as_f64() {
            if number.as_i64().is_none() && number.as_u64().is_none() && float.fract() == 0.0 && float >= 0.0 {
                rule.insert(key.to_string(), Value::from(float as u64));
            }
        }
    }
}

fn shown(value: Option<&Value>) -> String {
    value.map(|v| v.to_string()).unwrap_or_else(|| "undefined".to_string())
}

pub fn scope_defect(ctx: &Ctx, paths: Option<&Value>) -> Option<String> {
    let Some(Value::Object(map)) = paths else { return None };
    for (key, value) in map {
        let list: Vec<&Value> = match value {
            Value::Array(items) => items.iter().collect(),
            other => vec![other],
        };
        for entry in list {
            let Value::String(text) = entry else { continue };
            if text.trim().is_empty() {
                continue;
            }
            if let Err(refusal) = pattern_verdict(ctx, text) {
                return Some(format!("paths.{key}: {}", refusal.reason));
            }
        }
    }
    None
}

pub fn defect(ctx: &Ctx, rule: &Map<String, Value>, require_recovery: bool) -> Option<String> {
    schema_defect(rule, require_recovery).or_else(|| scope_defect(ctx, rule.get("paths")))
}

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

fn non_negative_integer(value: &Value, minimum: i64) -> bool {
    match value {
        Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                int >= minimum
            } else if number.as_u64().is_some() {
                true
            } else {
                number.as_f64().map(|f| f.fract() == 0.0 && f >= minimum as f64).unwrap_or(false)
            }
        }
        _ => false,
    }
}

fn is_nonempty_string(value: &Value) -> bool {
    matches!(value, Value::String(text) if !text.trim().is_empty())
}

pub fn schema_defect(rule: &Map<String, Value>, require_recovery: bool) -> Option<String> {
    let id = match rule.get("id") {
        Some(Value::String(id)) if !id.is_empty() => id,
        _ => return Some("thiếu id".to_string()),
    };
    if !valid_id(id) {
        return Some("id chỉ được chứa chữ, số, dấu chấm, gạch dưới và gạch ngang".to_string());
    }
    if !matches!(rule.get("desc"), Some(Value::String(desc)) if !desc.is_empty()) {
        return Some("thiếu desc".to_string());
    }
    let tier_ok = matches!(rule.get("tier"), Some(Value::String(tier)) if TIERS.contains(&tier.as_str()));
    if !tier_ok {
        return Some(format!("tier phải là {} (đang là {})", TIERS.join("|"), shown(rule.get("tier"))));
    }
    let Some(Value::Object(paths)) = rule.get("paths") else {
        return Some("thiếu paths".to_string());
    };
    for (key, value) in paths {
        if !PLATFORM_KEYS.contains(&key.as_str()) {
            return Some(format!("paths.{key} không phải mac|win|linux|all"));
        }
        let list: Vec<&Value> = match value {
            Value::Array(items) => items.iter().collect(),
            other => vec![other],
        };
        if list.is_empty() || list.iter().any(|entry| !is_nonempty_string(entry)) {
            return Some(format!("paths.{key} phải là string hoặc list string không rỗng"));
        }
    }
    if let Some(value) = rule.get("match") {
        let Value::String(pattern) = value else {
            return Some(format!("match phải là string (đang là {})", shown(Some(value))));
        };
        if regex_lite::Regex::new(pattern).is_err() {
            return Some(format!("match không phải regex hợp lệ (đang là {})", shown(Some(value))));
        }
    }
    if let Some(value) = rule.get("requireVerify") {
        let ok = matches!(value, Value::String(name) if VERIFY_NAMES.contains(&name.as_str()));
        if !ok {
            return Some(format!("requireVerify phải là {} (đang là {})", VERIFY_NAMES.join("|"), shown(Some(value))));
        }
    }
    if let Some(value) = rule.get("minAgeDays") {
        if !non_negative_integer(value, 0) {
            return Some(format!("minAgeDays phải là số nguyên >= 0 (đang là {})", shown(Some(value))));
        }
    }
    match rule.get("recoveryLabel") {
        None => {
            if require_recovery {
                return Some("thiếu recoveryLabel (download|rebuild)".to_string());
            }
        }
        Some(value) => {
            let ok = matches!(value, Value::String(label) if RECOVERY_LABELS.contains(&label.as_str()));
            if !ok {
                return Some(format!("recoveryLabel phải là download|rebuild (đang là {})", shown(Some(value))));
            }
        }
    }
    if let Some(busy) = rule.get("busyProcesses") {
        let ok = match busy {
            Value::Array(items) => {
                !items.is_empty()
                    && items.iter().all(|item| {
                        matches!(item, Value::String(name) if name.chars().any(|c| !(c == '/' || c == '\\' || c.is_whitespace())))
                    })
            }
            _ => false,
        };
        if !ok {
            return Some("busyProcesses phải là list string nêu tên tiến trình".to_string());
        }
    }
    if let Some(value) = rule.get("staleDays") {
        if !non_negative_integer(value, 1) {
            return Some(format!("staleDays phải là số nguyên >= 1 (đang là {})", shown(Some(value))));
        }
    }
    if let Some(value) = rule.get("gitClean") {
        if !value.is_boolean() {
            return Some(format!("gitClean phải là boolean (đang là {})", shown(Some(value))));
        }
    }
    if let Some(value) = rule.get("nativeCommand") {
        let Value::String(native) = value else {
            return Some(format!("nativeCommand phải là string (đang là {})", shown(Some(value))));
        };
        let first: String = if native.starts_with(|c: char| !c.is_whitespace()) {
            native.chars().take_while(|c| !c.is_whitespace()).collect()
        } else {
            String::new()
        };
        if first.contains('/') || first.contains('\\') {
            return Some("nativeCommand không được là đường dẫn".to_string());
        }
        if native.chars().any(|c| ";|&`$<>\n\r".contains(c)) {
            return Some("nativeCommand chứa ký tự cấm của shell".to_string());
        }
    }
    for key in rule.keys() {
        if !RULE_FIELDS.contains(&key.as_str()) {
            return Some(format!("trường không hợp lệ: {key}"));
        }
    }
    None
}
