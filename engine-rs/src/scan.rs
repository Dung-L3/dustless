use crate::guard::{is_protected_path, is_red_real};
use crate::pattern::{MAX_ENTRIES, matches_basename, patterns_verdict, paths_for_rule, resolve_pattern, Kind};
use crate::rules::load_rules;
use crate::space::free_space;
use crate::types::*;
use crate::util::{Ctx, PLATFORM, SEP, atime_ms, disk_bytes, mtime_ms, now_ms, resolve};
use crate::verify::verify;
use crate::walk::{Tree, walk_dir};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

// files of the build systems whose output folder is `build`; a `build` folder without one next to it is
// source (GN, Bazel, a tool's own code), not output, and is never offered (DECISIONS 216)
const BUILD_MARKERS: [&str; 9] = [
    "build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts", "pubspec.yaml", "package.json",
    "CMakeLists.txt", "pyproject.toml", "setup.py",
];

pub fn is_build_output(path: &str) -> bool {
    let p = std::path::Path::new(path);
    if p.file_name().map(|name| name != "build").unwrap_or(true) {
        return true;
    }
    let Some(parent) = p.parent() else { return false };
    BUILD_MARKERS.iter().any(|marker| parent.join(marker).exists())
}

const WALKS: usize = 4;
const DAY: f64 = 86_400_000.0;

#[derive(Default)]
pub struct ScanOptions {
    pub roots: Option<Vec<String>>,
    pub min_bytes: u64,
}

struct Candidate {
    rule: Rule,
    path: String,
}

struct Unscannable {
    rule: Rule,
    reasons: BTreeMap<String, BTreeSet<String>>,
    has_scannable: bool,
}

fn reason_from_code(code: &str) -> &'static str {
    match code {
        "ENOENT" => "absent",
        "EACCES" | "EPERM" => "no_access",
        _ => "error",
    }
}

pub fn within_roots(path: &str, roots: &[String]) -> bool {
    roots.iter().any(|root| {
        path == root || path.starts_with(&if root.ends_with(SEP) { root.clone() } else { format!("{root}{SEP}") })
    })
}

pub fn scan(ctx: &Ctx, opts: &ScanOptions) -> Result<ScanReport, String> {
    let started = now_ms();
    let free_before = free_space(opts.roots.as_ref().and_then(|roots| roots.first()).map(String::as_str).unwrap_or(&ctx.home));
    let rules = load_rules(ctx, None)?;
    let mut unscannable_map: BTreeMap<String, Unscannable> = BTreeMap::new();
    let candidates = candidates(ctx, &rules, opts.roots.as_deref(), &mut unscannable_map);
    let results: Mutex<Vec<(usize, Finding)>> = Mutex::new(Vec::new());
    let cursor = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..WALKS.min(candidates.len()) {
            scope.spawn(|| {
                loop {
                    let index = cursor.fetch_add(1, Ordering::SeqCst);
                    let Some(candidate) = candidates.get(index) else { break };
                    if let Some(finding) = inspect(ctx, &candidate.rule, &candidate.path) {
                        if finding.bytes >= opts.min_bytes {
                            results.lock().unwrap_or_else(|p| p.into_inner()).push((index, finding));
                        }
                    }
                }
            });
        }
    });
    let mut ordered = results.into_inner().unwrap_or_else(|p| p.into_inner());
    ordered.sort_by_key(|(index, _)| *index);
    let mut found: Vec<Finding> = ordered.into_iter().map(|(_, finding)| finding).collect();
    // equal sizes are common once bytes are whole blocks; order them by path so the report is deterministic
    found.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    let totals = tally(&found);
    let mut unscannable: Vec<UnscannableRule> = Vec::new();
    for (rule_id, data) in &unscannable_map {
        if data.has_scannable {
            continue;
        }
        // a real failure outranks "absent": a rule with one missing and one failing pattern reports the failure
        let primary = data.reasons.keys().find(|reason| reason.as_str() != "absent").or_else(|| data.reasons.keys().next()).cloned().unwrap_or_else(|| "error".to_string());
        let mut patterns: BTreeSet<String> = BTreeSet::new();
        for set in data.reasons.values() {
            patterns.extend(set.iter().cloned());
        }
        unscannable.push(UnscannableRule {
            rule_id: rule_id.clone(),
            tier: data.rule.tier,
            desc: data.rule.desc.clone(),
            reason: primary,
            path_patterns: patterns.into_iter().collect(),
        });
    }
    let mut summary = UnscannableSummary::default();
    for entry in &unscannable {
        match entry.reason.as_str() {
            "absent" => summary.absent += 1,
            "no_access" => summary.no_access += 1,
            "not_supported" => summary.not_supported += 1,
            "red" => summary.red += 1,
            "protected" => summary.protected += 1,
            _ => summary.error += 1,
        }
    }
    Ok(ScanReport {
        schema_version: SCHEMA_VERSION,
        findings: found,
        reclaimable: totals.green.bytes + totals.yellow.bytes,
        totals,
        free_before,
        platform: PLATFORM.to_string(),
        scanned_ms: (now_ms() - started).max(0.0) as u64,
        unscannable,
        unscannable_summary: summary,
    })
}

fn note(map: &mut Unscannable, reason: &str, value: &str) {
    map.reasons.entry(reason.to_string()).or_default().insert(value.to_string());
}

fn candidates(ctx: &Ctx, rules: &[Rule], roots: Option<&[String]>, unscannable: &mut BTreeMap<String, Unscannable>) -> Vec<Candidate> {
    let prefixes: Option<Vec<String>> = roots.map(|list| list.iter().map(|root| resolve(root)).collect());
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Candidate> = Vec::new();
    for rule in rules {
        let patterns = paths_for_rule(rule);
        let fresh = |reason: &str, values: &[String]| Unscannable {
            rule: rule.clone(),
            reasons: BTreeMap::from([(reason.to_string(), values.iter().cloned().collect())]),
            has_scannable: false,
        };
        if patterns.is_empty() {
            unscannable.insert(rule.id.clone(), fresh("not_supported", &[]));
            continue;
        }
        if let Err(refusal) = patterns_verdict(ctx, &patterns) {
            let reason = if refusal.kind == Kind::Protected { "protected" } else { "not_supported" };
            unscannable.insert(rule.id.clone(), fresh(reason, &patterns));
            continue;
        }
        let results: Vec<_> = patterns.iter().map(|pattern| resolve_pattern(ctx, pattern, MAX_ENTRIES)).collect();
        let mut has_any = false;
        let mut protected: HashSet<String> = HashSet::new();
        let mut data = unscannable
            .remove(&rule.id)
            .unwrap_or_else(|| Unscannable { rule: rule.clone(), reasons: BTreeMap::new(), has_scannable: false });
        for (result, pattern) in results.iter().zip(&patterns) {
            if let Some((code, pattern)) = &result.error {
                note(&mut data, reason_from_code(code), pattern);
            } else if result.paths.is_empty() {
                // the pattern resolved but matched nothing (an empty cache folder): nothing to scan, not an error
                note(&mut data, "absent", pattern);
            } else {
                for path in &result.paths {
                    if is_red_real(path) {
                        note(&mut data, "red", path);
                        continue;
                    }
                    if is_protected_path(ctx, path) {
                        note(&mut data, "protected", path);
                        protected.insert(path.clone());
                        continue;
                    }
                    has_any = true;
                    data.has_scannable = true;
                }
            }
        }
        unscannable.insert(rule.id.clone(), data);
        if !has_any {
            continue;
        }
        for path in results.iter().flat_map(|result| result.paths.iter()) {
            if seen.contains(path) || is_red_real(path) || protected.contains(path) {
                continue;
            }
            if !matches_basename(path, rule.match_name.as_deref()) || !is_build_output(path) {
                continue;
            }
            if let Some(list) = &prefixes {
                if !within_roots(path, list) {
                    continue;
                }
            }
            seen.insert(path.clone());
            out.push(Candidate { rule: rule.clone(), path: path.clone() });
        }
    }
    out
}

fn inspect(ctx: &Ctx, rule: &Rule, path: &str) -> Option<Finding> {
    let tree = walk(path);
    if tree.bytes == 0 {
        return None;
    }
    let age_days = ((now_ms() - tree.mtime) / DAY).max(0.0);
    let mut notes: Vec<Reason> = Vec::new();
    let mut tier = rule.tier;
    let mut verified = true;
    let mut blocked = false;
    if let Some(min) = rule.min_age_days {
        if age_days < min as f64 {
            tier = Tier::Yellow;
            notes.push(Reason::with("min_age", &[("age", format!("{age_days:.1}")), ("min", min.to_string())]));
        }
    }
    if rule.require_verify.is_some() {
        let verdict = verify(ctx, rule, path, false);
        verified = verdict.ok;
        if !verdict.ok {
            tier = Tier::Yellow;
            blocked = true;
            let mut params = verdict.params.clone().unwrap_or_default();
            params.insert("cause".to_string(), verdict.cause.clone().unwrap_or_else(|| "unknown".to_string()));
            notes.push(Reason { code: "verify_failed".to_string(), params: Some(params) });
        }
    }
    Some(Finding {
        rule_id: rule.id.clone(),
        tier,
        desc: rule.desc.clone(),
        path: path.to_string(),
        bytes: tree.bytes,
        mtime: tree.mtime,
        atime: tree.atime,
        age_days,
        verified,
        blocked,
        note: notes,
    })
}

fn walk(root: &str) -> Tree {
    let Ok(meta) = fs::symlink_metadata(root) else { return Tree { bytes: 0, mtime: 0.0, atime: 0.0 } };
    if meta.file_type().is_symlink() || meta.is_file() {
        return Tree { bytes: disk_bytes(&meta), mtime: mtime_ms(&meta), atime: atime_ms(&meta) };
    }
    walk_dir(root, mtime_ms(&meta), atime_ms(&meta))
}

fn tally(findings: &[Finding]) -> Totals {
    let mut totals = Totals::default();
    for finding in findings {
        let bucket = if finding.blocked {
            &mut totals.blocked
        } else {
            match finding.tier {
                Tier::Green => &mut totals.green,
                Tier::Yellow => &mut totals.yellow,
                Tier::Red => &mut totals.red,
                Tier::Blocked => &mut totals.blocked,
            }
        };
        bucket.count += 1;
        bucket.bytes += finding.bytes;
    }
    totals
}
