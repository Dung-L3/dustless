use super::VerifyResult;
use crate::pattern::expand;
use crate::util::{Ctx, basename, dirname, join, resolve};
use regex_lite::Regex;
use std::collections::BTreeMap;
use std::fs;

const VENDORED_DIRS: [&str; 9] = ["build", "SourcePackages", ".dartServer", "node_modules", ".gradle", ".pub-cache", "DerivedData", "Pods", "ephemeral"];
const CANDIDATE_FILES: [&str; 4] = ["gradle-wrapper.properties", "gradle.properties", "build.gradle", "build.gradle.kts"];
const PROJECT_MARKERS: [&str; 6] = [".git", "package.json", "pubspec.yaml", "gradlew", "settings.gradle", "settings.gradle.kts"];
const SKIP_DIRS: [&str; 18] = [
    "Library",
    "Applications",
    ".Trash",
    ".cache",
    ".npm",
    ".gradle",
    ".pub-cache",
    "node_modules",
    "Pictures",
    "Movies",
    "Music",
    "Documents",
    "Desktop",
    "Downloads",
    ".cargo",
    ".rustup",
    "go",
    "vendor",
];
const MAX_ENTRIES: i64 = 200_000;
const MAX_DEPTH: usize = 12;
const MAX_LISTED: usize = 5;

pub fn discover_project_roots(home: &str, depth: usize) -> Vec<String> {
    let mut found = Vec::new();
    walk_roots(home, 1, depth, &mut found);
    found
}

fn walk_roots(dir: &str, level: usize, depth: usize, found: &mut Vec<String>) {
    if level > depth {
        return;
    }
    let Ok(read) = fs::read_dir(dir) else { return };
    let entries: Vec<_> = read.filter_map(Result::ok).collect();
    let names: Vec<String> = entries.iter().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    if PROJECT_MARKERS.iter().any(|marker| names.iter().any(|name| name == marker)) {
        found.push(dir.to_string());
        return;
    }
    for (entry, name) in entries.iter().zip(&names) {
        let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
        if !is_dir || name.starts_with('.') || SKIP_DIRS.contains(&name.as_str()) {
            continue;
        }
        walk_roots(&join(dir, name), level + 1, depth, found);
    }
}

#[derive(Default)]
struct Project {
    wrapper: Option<String>,
    over: Option<String>,
}

pub fn gradle_version_unused(ctx: &Ctx, cache_version: &str, roots: Option<Vec<String>>) -> VerifyResult {
    let mut budget = MAX_ENTRIES;
    let mut candidates: Vec<String> = Vec::new();
    let search = roots.unwrap_or_else(|| discover_project_roots(&ctx.home, 5));
    for root in search {
        let absolute = resolve(&expand(ctx, &root));
        if is_vendored(&absolute) {
            continue;
        }
        candidates.extend(find_candidates(&absolute, MAX_DEPTH, &mut budget));
    }
    let mut projects: BTreeMap<String, Project> = BTreeMap::new();
    let pattern = Regex::new(r"(?i)gradle-([0-9]+(?:\.[0-9]+)*(?:-[A-Za-z0-9.]+)?)-(?:bin|all)\.zip").expect("pattern compiles");
    for file in &candidates {
        if is_vendored(file) {
            continue;
        }
        let Some(version) = distribution_version(&pattern, file) else { continue };
        let project = projects.entry(project_root_for(file)).or_default();
        if basename(file) == "gradle-wrapper.properties" {
            project.wrapper = Some(version);
        } else {
            project.over = Some(version);
        }
    }
    let users: Vec<String> = projects
        .iter()
        .filter(|(_, project)| project.over.as_ref().or(project.wrapper.as_ref()).map(String::as_str) == Some(cache_version))
        .map(|(root, _)| root.clone())
        .collect();
    if !users.is_empty() {
        let shown = users.iter().take(MAX_LISTED).cloned().collect::<Vec<_>>().join(", ");
        let rest = if users.len() > MAX_LISTED { format!(" (+{} more)", users.len() - MAX_LISTED) } else { String::new() };
        return VerifyResult::fail_with("gradle_used", &[("projects", format!("{shown}{rest}")), ("version", cache_version.to_string())]);
    }
    VerifyResult {
        ok: true,
        cause: None,
        params: Some(BTreeMap::from([("version".to_string(), cache_version.to_string()), ("scanned".to_string(), projects.len().to_string())])),
    }
}

fn find_candidates(root: &str, max_depth: usize, budget: &mut i64) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![(root.to_string(), 0usize)];
    while let Some((dir, depth)) = pending.pop() {
        if depth > max_depth || *budget <= 0 {
            continue;
        }
        let Ok(read) = fs::read_dir(&dir) else { continue };
        let entries: Vec<_> = read.filter_map(Result::ok).collect();
        *budget -= entries.len() as i64;
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let full = join(&dir, &name);
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if name.starts_with('.') || VENDORED_DIRS.contains(&name.as_str()) {
                    continue;
                }
                pending.push((full, depth + 1));
            } else if kind.is_file() && CANDIDATE_FILES.contains(&name.as_str()) {
                found.push(full);
            }
        }
    }
    found
}

fn is_vendored(file: &str) -> bool {
    file.split(|c| c == '/' || c == '\\').any(|segment| VENDORED_DIRS.contains(&segment))
}

fn project_root_for(file: &str) -> String {
    if basename(file) == "gradle-wrapper.properties" {
        dirname(&dirname(&dirname(file)))
    } else {
        dirname(file)
    }
}

fn distribution_version(pattern: &Regex, file: &str) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    text.split('\n').find_map(|line| pattern.captures(line).and_then(|caps| caps.get(1)).map(|m| m.as_str().to_string()))
}
