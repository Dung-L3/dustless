use super::Core;
use super::safety::*;
use crate::ojson::{J, obj, raw, strings, text};
use crate::render::describe_reason;
use crate::rules::user_rules_path;
use crate::space::{MeasuredPath, accounted_bytes, is_nested, total_bytes};
use crate::types::{ApplyStatus, Finding, ScanReport, Tier};
use crate::util::{Ctx, PLATFORM, exists};
use serde_json::{Map, Value};
use std::collections::HashMap;

pub type Args = Map<String, Value>;

pub struct ToolResult {
    pub text: String,
    pub structured: Option<J>,
    pub is_error: bool,
}

pub struct Tools<'a> {
    pub core: &'a dyn Core,
    pub ctx: &'a Ctx,
}

const PATHS_SHOWN: usize = 4;
const TIER_NAMES: [&str; 4] = ["green", "yellow", "red", "blocked"];

fn ok(body: String, structured: Option<J>, is_error: bool) -> ToolResult {
    ToolResult { text: body, structured, is_error }
}

fn opt_string(args: &Args, key: &str) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if !value.trim().is_empty() => Ok(Some(value.clone())),
        Some(_) => Err(format!("{key} must be a non-empty string.")),
    }
}

fn opt_enum(args: &Args, key: &str, allowed: &[&str], fallback: &str) -> Result<String, String> {
    match opt_string(args, key)? {
        None => Ok(fallback.to_string()),
        Some(value) if allowed.contains(&value.as_str()) => Ok(value),
        Some(_) => Err(format!("{key} must be one of: {}.", allowed.join(", "))),
    }
}

fn opt_number(args: &Args, key: &str) -> Result<u64, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) if value.is_finite() && value >= 0.0 => Ok(value.ceil() as u64),
            _ => Err(format!("{key} must be a number >= 0.")),
        },
        Some(_) => Err(format!("{key} must be a number >= 0.")),
    }
}

fn opt_boolean(args: &Args, key: &str, fallback: bool) -> Result<bool, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(fallback),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(format!("{key} must be true or false.")),
    }
}

fn opt_list(args: &Args, key: &str) -> Result<Vec<String>, String> {
    let bad = || format!("{key} must be an array of non-empty strings.");
    match args.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::String(value) if !value.trim().is_empty() => Ok(value.clone()),
                _ => Err(bad()),
            })
            .collect(),
        Some(_) => Err(bad()),
    }
}

fn collect(problems: &mut Vec<String>, label: &str, guard: Result<(), String>) {
    if let Err(message) = guard {
        problems.push(format!("{label}: {message}"));
    }
}

fn utf16(text: &str) -> usize {
    text.encode_utf16().count()
}

struct Summary {
    rule_id: String,
    tier: Tier,
    bytes: u64,
    count: usize,
    verified: bool,
    blocked: bool,
    note: String,
    paths: Vec<String>,
    paths_hidden: usize,
}

fn summarize(findings: &[&Finding]) -> Vec<Summary> {
    let mut order: Vec<&str> = Vec::new();
    for finding in findings {
        if !order.contains(&finding.rule_id.as_str()) {
            order.push(&finding.rule_id);
        }
    }
    let mut summaries: Vec<Summary> = order
        .iter()
        .map(|id| {
            let found: Vec<&&Finding> = findings.iter().filter(|f| f.rule_id == *id).collect();
            let notes: Vec<String> = found.iter().map(|f| note_text(f)).filter(|n| !n.is_empty()).collect();
            Summary {
                rule_id: id.to_string(),
                tier: found[0].tier,
                bytes: found.iter().map(|f| f.bytes).sum(),
                count: found.len(),
                verified: found.iter().all(|f| f.verified),
                blocked: found.iter().any(|f| f.blocked),
                note: notes.join(" | "),
                paths: found.iter().take(PATHS_SHOWN).map(|f| f.path.clone()).collect(),
                paths_hidden: found.len().saturating_sub(PATHS_SHOWN),
            }
        })
        .collect();
    summaries.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    summaries
}

fn summary_row(home: &str, summary: &Summary) -> Vec<String> {
    let tier = if summary.blocked { format!("BLOCKED {}", summary.tier.name()) } else { summary.tier.name().to_string() };
    let more = if summary.count > 1 { format!(" (+{} more)", summary.count - 1) } else { String::new() };
    vec![
        summary.rule_id.clone(),
        tier,
        summary.count.to_string(),
        format_bytes(summary.bytes),
        format!("{}{more}", display_path(home, summary.paths.first().map(String::as_str).unwrap_or(""))),
    ]
}

fn summary_json(summary: &Summary) -> J {
    obj(vec![
        ("rule_id", text(&summary.rule_id)),
        ("tier", text(summary.tier.name())),
        ("bytes", J::Int(summary.bytes as i64)),
        ("count", J::Int(summary.count as i64)),
        ("verified", J::Bool(summary.verified)),
        ("blocked", J::Bool(summary.blocked)),
        ("note", text(&summary.note)),
        ("paths", strings(&summary.paths)),
        ("paths_hidden", J::Int(summary.paths_hidden as i64)),
    ])
}

fn slot(totals: &[(&'static str, u64, u64)], key: &str) -> Option<usize> {
    totals.iter().position(|t| t.0 == key)
}

fn tally(findings: &[&Finding]) -> Vec<(&'static str, u64, u64)> {
    let mut totals: Vec<(&'static str, u64, u64)> = TIER_NAMES.iter().map(|name| (*name, 0, 0)).collect();
    for finding in findings {
        let key = if finding.blocked { "blocked" } else { finding.tier.name() };
        if let Some(at) = slot(&totals, key) {
            totals[at].1 += 1;
            if key == "blocked" || key == "red" {
                totals[at].2 += finding.bytes;
            }
        }
    }
    let mut countable: Vec<&&Finding> =
        findings.iter().filter(|f| !f.blocked && matches!(f.tier, Tier::Green | Tier::Yellow)).collect();
    countable.sort_by_key(|f| utf16(&f.path));
    let mut claimed: Vec<&str> = Vec::new();
    let mut counted: Vec<&str> = Vec::new();
    for finding in countable {
        if claimed.iter().any(|parent| is_nested(&finding.path, parent)) {
            continue;
        }
        claimed.push(&finding.path);
        counted.push(&finding.path);
    }
    for finding in findings {
        let key = if finding.blocked { "blocked" } else { finding.tier.name() };
        if key != "blocked" && key != "red" && counted.contains(&finding.path.as_str()) {
            if let Some(at) = slot(&totals, key) {
                totals[at].2 += finding.bytes;
            }
        }
    }
    totals
}

fn measured(findings: &[&Finding]) -> Vec<MeasuredPath> {
    findings.iter().map(|f| MeasuredPath { path: f.path.clone(), bytes: f.bytes }).collect()
}

impl Tools<'_> {
    fn scan(&self, args: &Args) -> Result<ToolResult, String> {
        let rule_id = opt_string(args, "rule_id")?;
        let roots = opt_list(args, "roots")?;
        let min_bytes = opt_number(args, "min_bytes")?;
        let report: ScanReport = self.core.scan(if roots.is_empty() { None } else { Some(roots) }, min_bytes)?;
        let findings: Vec<&Finding> = match &rule_id {
            Some(id) => report.findings.iter().filter(|f| &f.rule_id == id).collect(),
            None => report.findings.iter().collect(),
        };
        if let (Some(id), true) = (&rule_id, findings.is_empty()) {
            let body = format!(
                "No findings for rule_id \"{id}\". It may not exist, or nothing matched on this machine. Call list_rules for valid ids, or scan without rule_id."
            );
            let structured = obj(vec![("rule_id", text(id)), ("findings_total", J::Int(report.findings.len() as i64))]);
            return Ok(ok(body, Some(structured), true));
        }
        let summaries = summarize(&findings);
        let totals = tally(&findings);
        let countable: Vec<&Finding> = findings.iter().copied().filter(|f| !f.blocked && matches!(f.tier, Tier::Green | Tier::Yellow)).collect();
        let reclaimable = accounted_bytes(&measured(&countable));
        let home = &self.ctx.home;
        let summary_rows: Vec<Vec<String>> = summaries.iter().map(|s| summary_row(home, s)).collect();
        let tier_rows: Vec<Vec<String>> =
            totals.iter().map(|(name, count, bytes)| vec![name.to_string(), count.to_string(), format_bytes(*bytes)]).collect();
        let body = [
            format!(
                "Dustless scan - {}, {}ms, {} of {} findings. Nothing was deleted.",
                report.platform,
                report.scanned_ms,
                findings.len(),
                report.findings.len()
            ),
            table(&["rule_id", "tier", "items", "size", "path"], &summary_rows),
            table(&["tier", "items", "size"], &tier_rows),
            format!("Free before: {}. Reclaimable: {}.", format_bytes(report.free_before), format_bytes(reclaimable)),
            if rule_id.is_some() {
                String::new()
            } else {
                "Next: call apply with rule_ids. It refuses to delete unless you also pass confirm: true.".to_string()
            },
        ]
        .join("\n\n");
        let totals_json = J::Obj(
            totals
                .iter()
                .map(|(name, count, bytes)| {
                    (name.to_string(), obj(vec![("count", J::Int(*count as i64)), ("bytes", J::Int(*bytes as i64))]))
                })
                .collect(),
        );
        let structured = obj(vec![
            ("scanned_ms", J::Int(report.scanned_ms as i64)),
            ("findings_total", J::Int(report.findings.len() as i64)),
            ("findings_shown", J::Int(findings.len() as i64)),
            ("free_before", J::Int(report.free_before as i64)),
            ("reclaimable", J::Int(reclaimable as i64)),
            ("totals", totals_json),
            ("rules", J::Arr(summaries.iter().map(summary_json).collect())),
        ]);
        Ok(ok(body, Some(structured), false))
    }

    fn apply(&self, args: &Args) -> Result<ToolResult, String> {
        let rule_ids = opt_list(args, "rule_ids")?;
        let tier = opt_enum(args, "tier", &["green", "yellow"], "green")?;
        let confirm = opt_boolean(args, "confirm", false)?;
        let allow_large = opt_boolean(args, "allow_large", false)?;
        let report = self.core.scan(None, 0)?;
        let rules = self.core.load_rules()?;
        let selected: Vec<&Finding> = report.findings.iter().filter(|f| rule_ids.contains(&f.rule_id)).collect();
        let known: Vec<String> = rules.iter().map(|rule| rule.id.clone()).collect();
        let mut problems: Vec<String> = Vec::new();
        collect(&mut problems, "rule ids", assert_no_unknown_rules(&rule_ids, &known));
        collect(&mut problems, "tier", selected.iter().try_for_each(|f| assert_tier_permitted(f, &tier)));
        collect(&mut problems, "red-path guard", selected.iter().try_for_each(|f| assert_path_deletable(self.ctx, f)));
        collect(&mut problems, "verification", selected.iter().try_for_each(|f| assert_not_blocked(f)));
        collect(&mut problems, "size cap", assert_within_agent_cap(&selected, allow_large).map(|_| ()));
        collect(&mut problems, "confirmation", assert_agent_can_delete(&rule_ids, confirm));
        if selected.is_empty() {
            problems.push("targets: no requested rule id matched anything. Call scan and use ids from its result.".to_string());
        }
        let bytes = accounted_bytes(&measured(&selected));
        if !problems.is_empty() {
            let plan = self.plan(&rule_ids, &tier, confirm, allow_large, bytes, &selected, &problems);
            let mut parts = vec!["REFUSED - nothing was deleted.".to_string()];
            parts.extend(problems.iter().map(|problem| format!("- {problem}")));
            parts.push(format!(
                "{} finding(s), {}, would be deleted once every problem above is resolved.",
                selected.len(),
                format_bytes(bytes)
            ));
            parts.push("Apply is all-or-nothing. Fix every problem, then re-send the identical request with confirm: true.".to_string());
            return Ok(ok(parts.join("\n\n"), Some(plan), true));
        }
        let mut tiers: HashMap<String, String> = HashMap::new();
        for finding in &selected {
            if finding.tier == Tier::Yellow {
                tiers.insert(finding.rule_id.clone(), "yellow".to_string());
            } else {
                tiers.entry(finding.rule_id.clone()).or_insert_with(|| "green".to_string());
            }
        }
        let mut narrowed = report.clone();
        narrowed.findings = selected.iter().map(|f| (*f).clone()).collect();
        let result = self.core.apply(&narrowed, tiers)?;
        let not_deleted: Vec<_> = result.outcomes.iter().filter(|o| o.status != ApplyStatus::Deleted).collect();
        let home = &self.ctx.home;
        let rows: Vec<Vec<String>> = result
            .outcomes
            .iter()
            .map(|o| {
                vec![
                    o.rule_id.clone(),
                    o.tier.name().to_string(),
                    format!("{:?}", o.status).to_lowercase(),
                    format_bytes(o.bytes),
                    display_path(home, &o.path),
                    o.detail.as_ref().map(describe_reason).unwrap_or_else(|| "-".to_string()),
                ]
            })
            .collect();
        let body = [
            format!(
                "Deleted {} of {} finding(s) ({}). Volume free space rose by {} over {}ms.",
                result.outcomes.len() - not_deleted.len(),
                result.outcomes.len(),
                format_bytes(result.deleted_bytes),
                format_bytes(result.freed),
                result.elapsed_ms
            ),
            table(&["rule_id", "tier", "status", "bytes", "path", "detail"], &rows),
            if not_deleted.is_empty() {
                "All requested findings were deleted.".to_string()
            } else {
                format!("{} finding(s) were NOT deleted - see the detail column.", not_deleted.len())
            },
        ]
        .join("\n\n");
        let deleted = result.outcomes.iter().filter(|o| o.status == ApplyStatus::Deleted).map(|o| {
            obj(vec![("rule_id", text(&o.rule_id)), ("path", text(&o.path)), ("bytes", J::Int(o.bytes as i64))])
        });
        let missed = not_deleted.iter().map(|o| {
            obj(vec![
                ("rule_id", text(&o.rule_id)),
                ("path", text(&o.path)),
                ("status", text(&format!("{:?}", o.status).to_lowercase())),
                ("detail", text(&o.detail.as_ref().map(describe_reason).unwrap_or_default())),
            ])
        });
        let structured = obj(vec![
            ("freed", J::Int(result.freed as i64)),
            ("free_before", J::Int(result.free_before as i64)),
            ("free_after", J::Int(result.free_after as i64)),
            ("elapsed_ms", J::Int(result.elapsed_ms as i64)),
            ("deleted", J::Arr(deleted.collect())),
            ("not_deleted", J::Arr(missed.collect())),
        ]);
        Ok(ok(body, Some(structured), false))
    }

    #[allow(clippy::too_many_arguments)]
    fn plan(&self, requested: &[String], tier: &str, confirm: bool, allow_large: bool, bytes: u64, selected: &[&Finding], problems: &[String]) -> J {
        let would_delete = selected.iter().map(|f| {
            obj(vec![
                ("rule_id", text(&f.rule_id)),
                ("tier", text(f.tier.name())),
                ("path", text(&f.path)),
                ("bytes", J::Int(f.bytes as i64)),
                ("verified", J::Bool(f.verified)),
                ("note", raw(&f.note)),
            ])
        });
        let no_matches: Vec<String> = requested.iter().filter(|id| !selected.iter().any(|f| &f.rule_id == *id)).cloned().collect();
        obj(vec![
            ("requested", strings(requested)),
            ("tier", text(tier)),
            ("permitted_tiers", J::Arr(permitted_tiers(tier).iter().map(|t| text(t)).collect())),
            ("confirm", J::Bool(confirm)),
            ("allow_large", J::Bool(allow_large)),
            ("total_bytes", J::Int(bytes as i64)),
            ("would_delete", J::Arr(would_delete.collect())),
            ("no_matches", strings(&no_matches)),
            ("problems", strings(problems)),
        ])
    }

    fn list_rules(&self, args: &Args) -> Result<ToolResult, String> {
        let only = opt_enum(args, "tier", &["green", "yellow"], "all")?;
        let rules: Vec<_> = self.core.load_rules()?.into_iter().filter(|rule| only == "all" || rule.tier.name() == only).collect();
        let rows: Vec<Vec<String>> = rules
            .iter()
            .map(|rule| {
                let paths: Vec<String> = rule.paths.values().flat_map(|list| list.entries()).collect();
                vec![rule.id.clone(), rule.tier.name().to_string(), paths.join(" "), rule.desc.clone()]
            })
            .collect();
        let body = [format!("{} rules. Sizes are only known after scan.", rules.len()), table(&["rule_id", "tier", "paths", "description"], &rows)].join("\n\n");
        let structured = obj(vec![("count", J::Int(rules.len() as i64)), ("rules", raw(&rules))]);
        Ok(ok(body, Some(structured), false))
    }

    fn free_space(&self, args: &Args) -> Result<ToolResult, String> {
        let path = opt_string(args, "path")?.unwrap_or_else(|| self.ctx.home.clone());
        let free = self.core.free_space(&path);
        let total = total_bytes(&path).unwrap_or(0);
        let used = total.saturating_sub(free);
        let percent = if total > 0 { (used as f64 / total as f64 * 1000.0).round() / 10.0 } else { 0.0 };
        let shown = if percent.fract() == 0.0 { format!("{}", percent as u64) } else { format!("{percent}") };
        let body = format!("{path}: {} free of {} ({shown}% used).", format_bytes(free), format_bytes(total));
        let structured = obj(vec![
            ("path", text(&path)),
            ("free", J::Int(free as i64)),
            ("total", J::Int(total as i64)),
            ("used", J::Int(used as i64)),
            ("percent_used", J::Num(percent)),
        ]);
        Ok(ok(body, Some(structured), false))
    }

    fn doctor(&self) -> Result<ToolResult, String> {
        let rules = self.core.load_rules()?;
        let rules_file = user_rules_path(self.ctx);
        let (release, version) = uname();
        let count_of = |tier: Tier| rules.iter().filter(|rule| rule.tier == tier).count() as i64;
        let checks: Vec<(&str, J, String)> = vec![
            ("platform", text(node_platform()), node_platform().to_string()),
            ("os.version", text(&format!("{release} ({version})")), format!("{release} ({version})")),
            ("runtime", text(&runtime()), runtime()),
            ("cwd", text(&cwd()), cwd()),
            ("home", text(&self.ctx.home), self.ctx.home.clone()),
            ("rules.file", text(&rules_file), rules_file.clone()),
            ("rules.file_exists", J::Bool(exists(&rules_file)), exists(&rules_file).to_string()),
            ("rules.loaded", J::Int(rules.len() as i64), rules.len().to_string()),
            ("rules.green", J::Int(count_of(Tier::Green)), count_of(Tier::Green).to_string()),
            ("rules.yellow", J::Int(count_of(Tier::Yellow)), count_of(Tier::Yellow).to_string()),
            ("disk.free", J::Int(self.core.free_space(&self.ctx.home) as i64), self.core.free_space(&self.ctx.home).to_string()),
            ("disk.total", J::Int(total_bytes(&self.ctx.home).unwrap_or(0) as i64), total_bytes(&self.ctx.home).unwrap_or(0).to_string()),
            ("safety.confirm_required", J::Bool(true), "true".to_string()),
            ("safety.max_delete_bytes", J::Int(MAX_AGENT_DELETE_BYTES as i64), MAX_AGENT_DELETE_BYTES.to_string()),
            ("safety.red_list_blocked", J::Bool(true), "true".to_string()),
        ];
        let rows: Vec<Vec<String>> = checks.iter().map(|(key, _, shown)| vec![key.to_string(), shown.clone()]).collect();
        let body = format!("Dustless doctor\n\n{}", table(&["key", "value"], &rows));
        let structured = J::Obj(checks.into_iter().map(|(key, value, _)| (key.to_string(), value)).collect());
        Ok(ok(body, Some(structured), false))
    }

    pub fn run(&self, name: &str, args: &Args) -> Option<Result<ToolResult, String>> {
        Some(match name {
            "scan" => self.scan(args),
            "apply" => self.apply(args),
            "list_rules" => self.list_rules(args),
            "free_space" => self.free_space(args),
            "doctor" => self.doctor(),
            _ => return None,
        })
    }
}

fn node_platform() -> &'static str {
    match PLATFORM {
        "mac" => "darwin",
        "win" => "win32",
        other => other,
    }
}

fn runtime() -> String {
    format!("dustless-rs {}", crate::cli::version())
}

fn cwd() -> String {
    std::env::current_dir().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(unix)]
fn uname() -> (String, String) {
    let mut info: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut info) } != 0 {
        return (String::new(), String::new());
    }
    let read = |field: &[libc::c_char]| {
        let bytes: Vec<u8> = field.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    (read(&info.release), read(&info.version))
}

#[cfg(not(unix))]
fn uname() -> (String, String) {
    (String::new(), String::new())
}
