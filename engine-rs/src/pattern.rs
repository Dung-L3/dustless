use crate::guard::{is_red, protected_prefix};
use crate::util::{Ctx, PLATFORM, SEP, errno_code, exists, join, resolve, split_segments};
use std::fs;

pub const MAX_DEPTH: usize = 12;
pub const MAX_ENTRIES: i64 = 20_000;

type Slot = Option<String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Protected,
    Unsupported,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub kind: Kind,
    pub reason: String,
}

fn refuse(kind: Kind, reason: &str) -> Result<(), Refusal> {
    Err(Refusal { kind, reason: reason.to_string() })
}

fn has_drive(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

pub fn expand(ctx: &Ctx, pattern: &str) -> String {
    let mut out = pattern.to_string();
    if cfg!(windows) {
        out = expand_env(&out);
    }
    if out == "~" || out.starts_with("~/") || out.starts_with("~\\") {
        format!("{}{}", ctx.home, &out[1..])
    } else {
        out
    }
}

fn expand_env(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('%') {
        out.push_str(&rest[..open]);
        let tail = &rest[open + 1..];
        match tail.find('%') {
            Some(close) if valid_env_name(&tail[..close]) => {
                out.push_str(&std::env::var(&tail[..close]).unwrap_or_default());
                rest = &tail[close + 1..];
            }
            _ => {
                out.push('%');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

fn valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn pattern_slots(ctx: &Ctx, pattern: &str) -> Result<(Vec<Slot>, bool), String> {
    let anchored = pattern.starts_with('~');
    let expanded = expand(ctx, pattern);
    let text = if cfg!(windows) { expanded.replace('\\', "/") } else { expanded };
    let mut slots: Vec<Slot> = Vec::new();
    let mut rest = text.as_str();
    let absolute;
    if has_drive(&text) {
        absolute = true;
        slots.push(Some(text[..2].to_string()));
        rest = &text[2..];
    } else if text.starts_with('/') {
        absolute = true;
    } else {
        absolute = false;
        slots.extend(split_segments(&resolve(".")).into_iter().map(Some));
    }
    for segment in split_segments(rest) {
        if segment == "." {
            continue;
        }
        if segment == ".." {
            match slots.last() {
                None => {
                    if !absolute {
                        return Err("path tương đối đi ra ngoài gốc hệ thống".to_string());
                    }
                    continue;
                }
                Some(None) => return Err(".. sau ký tự đại diện không thể chứng minh an toàn".to_string()),
                Some(Some(_)) => {
                    slots.pop();
                    continue;
                }
            }
        }
        if segment.contains("**") {
            return Err("** không được hỗ trợ, dùng từng đoạn * riêng biệt".to_string());
        }
        slots.push(if segment.contains('*') { None } else { Some(segment) });
    }
    Ok((slots, anchored))
}

fn compatible(slots: &[Slot], target: &[String]) -> bool {
    slots.len() == target.len()
        && slots.iter().zip(target).all(|(slot, want)| match slot {
            None => true,
            Some(have) => have == want,
        })
}

fn starts_within(slots: &[Slot], home: &[String]) -> bool {
    slots.len() >= home.len() && compatible(&slots[..home.len()], home)
}

pub fn pattern_verdict(ctx: &Ctx, pattern: &str) -> Result<(), Refusal> {
    let (slots, anchored) = match pattern_slots(ctx, pattern) {
        Ok(parsed) => parsed,
        Err(reason) => return refuse(Kind::Unsupported, &reason),
    };
    if split_segments(&expand(ctx, pattern)).len() > MAX_DEPTH {
        return refuse(Kind::Unsupported, &format!("path quá sâu (tối đa {MAX_DEPTH} đoạn)"));
    }
    let home = split_segments(&resolve(&ctx.home));
    if slots.is_empty() {
        return refuse(Kind::Protected, "phạm vi rule là gốc hệ thống");
    }
    if compatible(&slots, &home) {
        return refuse(Kind::Protected, "phạm vi rule là chính $HOME");
    }
    for length in 1..home.len() {
        if compatible(&slots, &home[..length]) {
            return refuse(Kind::Protected, "phạm vi rule là thư mục cha của $HOME");
        }
    }
    if slots.len() == home.len() + 1 && starts_within(&slots, &home) && slots[home.len()].is_none() {
        return refuse(Kind::Protected, "phạm vi rule chọn thư mục con trực tiếp của $HOME");
    }
    let volumes = slots.first().map(|slot| slot.as_deref() == Some("Volumes")).unwrap_or(false);
    if slots.len() == 1 && volumes {
        return refuse(Kind::Protected, "phạm vi rule là thư mục gốc của các ổ đĩa đã mount");
    }
    if slots.len() == 2 && volumes {
        return refuse(Kind::Protected, "phạm vi rule chọn thư mục gốc của một ổ đĩa đã mount");
    }
    if anchored && !(slots.len() > home.len() && starts_within(&slots, &home)) {
        return refuse(Kind::Protected, "phạm vi rule đi ra ngoài $HOME");
    }
    let wildcard = slots.iter().position(Option::is_none).unwrap_or(slots.len());
    let fixed: Vec<&str> = slots[..wildcard].iter().filter_map(|slot| slot.as_deref()).collect();
    if !fixed.is_empty() {
        if let Some(held) = protected_prefix(ctx, &format!("/{}", fixed.join("/"))) {
            return refuse(Kind::Protected, held);
        }
    }
    Ok(())
}

pub fn patterns_verdict(ctx: &Ctx, patterns: &[String]) -> Result<(), Refusal> {
    for pattern in patterns {
        pattern_verdict(ctx, pattern)?;
    }
    Ok(())
}

pub struct Resolved {
    pub paths: Vec<String>,
    pub error: Option<(String, String)>,
}

enum Step {
    Literal(String),
    Glob(String),
}

pub fn glob_match(segment: &str, name: &str) -> bool {
    let pieces: Vec<&str> = segment.split('*').collect();
    if pieces.len() == 1 {
        return segment == name;
    }
    // shell semantics: `*` never matches a hidden name unless the segment itself starts with a dot (DECISIONS 216)
    if name.starts_with('.') && !segment.starts_with('.') {
        return false;
    }
    let first = pieces[0];
    let last = pieces[pieces.len() - 1];
    if name.len() < first.len() + last.len() || !name.starts_with(first) || !name.ends_with(last) {
        return false;
    }
    let mut cursor = first.len();
    let limit = name.len() - last.len();
    for piece in &pieces[1..pieces.len() - 1] {
        match name[cursor..limit].find(piece) {
            Some(at) => cursor += at + piece.len(),
            None => return false,
        }
    }
    true
}

fn plan_steps(ctx: &Ctx, pattern: &str) -> (String, Vec<Step>) {
    let expanded = expand(ctx, pattern);
    let text = if cfg!(windows) { expanded.replace('\\', "/") } else { expanded };
    let drive = if has_drive(&text) { text[..2].to_string() } else { String::new() };
    let rest = if drive.is_empty() { text.as_str() } else { &text[2..] };
    let root = if !drive.is_empty() {
        format!("{drive}{SEP}")
    } else if rest.starts_with(SEP) {
        SEP.to_string()
    } else {
        String::new()
    };
    let segments = split_segments(rest);
    let index = segments.iter().position(|segment| segment.contains('*')).unwrap_or(segments.len());
    let base = if index == 0 {
        resolve(if root.is_empty() { "." } else { &root })
    } else {
        resolve(&format!("{root}{}", segments[..index].join(&SEP.to_string())))
    };
    let steps = segments[index..]
        .iter()
        .map(|segment| if segment.contains('*') { Step::Glob(segment.clone()) } else { Step::Literal(segment.clone()) })
        .collect();
    (base, steps)
}

fn failure(code: &str, pattern: &str) -> Resolved {
    Resolved { paths: Vec::new(), error: Some((code.to_string(), pattern.to_string())) }
}

pub fn resolve_pattern(ctx: &Ctx, pattern: &str, max_entries: i64) -> Resolved {
    let (base, steps) = plan_steps(ctx, pattern);
    if !steps.iter().any(|step| matches!(step, Step::Glob(_))) {
        let full = resolve(&expand(ctx, pattern));
        if exists(&full) {
            return Resolved { paths: vec![full], error: None };
        }
        return match fs::metadata(&full) {
            Ok(_) => failure("EACCES", pattern),
            Err(err) => failure(&errno_code(&err), pattern),
        };
    }
    let mut current = vec![base.clone()];
    let mut budget = max_entries;
    for step in &steps {
        let mut next: Vec<String> = Vec::new();
        for dir in &current {
            match step {
                Step::Literal(value) => {
                    let full = join(dir, value);
                    if exists(&full) {
                        next.push(full);
                    }
                }
                Step::Glob(segment) => {
                    let entries = match fs::read_dir(dir) {
                        Ok(entries) => entries.filter_map(Result::ok).collect::<Vec<_>>(),
                        // a symlink to a file, a dangling symlink or a loop is not a folder to glob in; skip it
                        // instead of failing the whole pattern (DECISIONS 216)
                        Err(err) if *dir != base && matches!(errno_code(&err).as_str(), "ENOTDIR" | "ENOENT" | "ELOOP") => continue,
                        Err(err) => return failure(&errno_code(&err), pattern),
                    };
                    budget -= entries.len() as i64;
                    if budget < 0 {
                        return failure("EBUDGET", pattern);
                    }
                    for entry in entries {
                        let is_dir_or_link = entry.file_type().map(|t| t.is_dir() || t.is_symlink()).unwrap_or(false);
                        if !is_dir_or_link {
                            continue;
                        }
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if !glob_match(segment, &name) {
                            continue;
                        }
                        let full = join(dir, &name);
                        if is_red(&full) || name.to_lowercase() == "downloads" {
                            continue;
                        }
                        next.push(full);
                    }
                }
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    let mut paths: Vec<String> = current.iter().map(|path| resolve(path)).collect();
    paths.sort();
    Resolved { paths, error: None }
}

pub fn paths_for_rule(rule: &crate::types::Rule) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (key, value) in &rule.paths {
        if key != "all" && key != PLATFORM {
            continue;
        }
        for entry in value.entries() {
            if !entry.is_empty() && !out.contains(&entry) {
                out.push(entry);
            }
        }
    }
    out
}

pub fn matches_basename(path: &str, pattern: Option<&str>) -> bool {
    let Some(pattern) = pattern else { return true };
    let name = split_segments_any(path).pop().unwrap_or_default();
    match regex_lite::Regex::new(pattern) {
        Ok(re) => re.is_match(&name),
        Err(_) => false,
    }
}

fn split_segments_any(path: &str) -> Vec<String> {
    path.split(|c| c == '/' || c == '\\').filter(|part| !part.is_empty()).map(str::to_string).collect()
}
