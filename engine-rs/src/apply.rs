use crate::busy::{ProcessEntry, process_name, running_commands};
use crate::ignore::{IgnoreEntry, is_ignored, load_ignores};
use crate::guard::{RealGuard, Refusal, is_home_or_ancestor, is_red, real_guard, refusal_code};
use crate::pattern::{patterns_verdict, paths_for_rule};
use crate::rules::load_rules;
use crate::space::{MeasuredPath, accounted_bytes, free_space, tree_usage};
use crate::types::*;
use crate::util::{Ctx, errno_code, is_not_found, now_ms, path_root, resolve};
use crate::verify::{git::git_clean, verify};
use std::collections::{HashMap, HashSet};
use std::fs;

const DAY: f64 = 86_400_000.0;
const RETRYABLE: [&str; 4] = ["EBUSY", "EPERM", "EACCES", "ENOTEMPTY"];

pub struct Options<'a> {
    pub tiers: Option<HashMap<String, String>>,
    pub assume_yes: bool,
    pub on_prompt: Option<&'a dyn Fn(&Finding) -> bool>,
    pub only: Option<HashSet<String>>,
    pub before_delete: Option<&'a dyn Fn()>,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options { tiers: None, assume_yes: false, on_prompt: None, only: None, before_delete: None }
    }
}

struct Busy {
    listing: Option<Option<Vec<ProcessEntry>>>,
}

impl Busy {
    fn get(&mut self) -> Option<&Vec<ProcessEntry>> {
        self.listing.get_or_insert_with(running_commands).as_ref()
    }
}

pub fn apply(ctx: &Ctx, report: &ScanReport, opts: &Options) -> Result<ApplyReport, String> {
    let started = now_ms();
    let rules: HashMap<String, Rule> = load_rules(ctx, None)?.into_iter().map(|rule| (rule.id.clone(), rule)).collect();
    let ignores = load_ignores(ctx)?;
    let mut busy = Busy { listing: None };
    let outcomes: Vec<ApplyOutcome> = report.findings.iter().map(|finding| run(ctx, finding, opts, &rules, &mut busy, &ignores)).collect();
    let free_after = free_space(&ctx.home);
    let deleted: Vec<MeasuredPath> = outcomes
        .iter()
        .filter(|outcome| outcome.status == ApplyStatus::Deleted)
        .map(|outcome| MeasuredPath { path: outcome.path.clone(), bytes: outcome.bytes })
        .collect();
    Ok(ApplyReport {
        schema_version: SCHEMA_VERSION,
        outcomes,
        deleted_bytes: accounted_bytes(&deleted),
        freed: free_after.saturating_sub(report.free_before),
        free_before: report.free_before,
        free_after,
        elapsed_ms: (now_ms() - started).max(0.0) as u64,
    })
}

fn run(ctx: &Ctx, finding: &Finding, opts: &Options, rules: &HashMap<String, Rule>, busy: &mut Busy, ignores: &[IgnoreEntry]) -> ApplyOutcome {
    let target = resolve(&finding.path);
    let mut outcome = ApplyOutcome {
        rule_id: finding.rule_id.clone(),
        tier: finding.tier,
        path: target.clone(),
        status: ApplyStatus::Skipped,
        bytes: 0,
        detail: None,
    };
    if let Some(guard) = refusal(ctx, &target) {
        outcome.status = ApplyStatus::Failed;
        outcome.detail = Some(guard);
        return outcome;
    }
    if is_ignored(ignores, &finding.rule_id, &target) {
        outcome.detail = Some(Reason::new("ignored"));
        return outcome;
    }
    if finding.blocked {
        let cause = finding.note.first().and_then(|n| n.params.as_ref()).and_then(|p| p.get("cause")).cloned().unwrap_or_else(|| "unknown".to_string());
        outcome.detail = Some(Reason::with("verify_failed", &[("cause", cause)]));
        return outcome;
    }
    if let Some(only) = &opts.only {
        if !only.contains(&target) {
            outcome.detail = Some(Reason::new("not_selected"));
            return outcome;
        }
    }
    let present = match fs::symlink_metadata(&target) {
        Ok(_) => true,
        Err(err) => !is_not_found(&err),
    };
    if !present {
        outcome.detail = Some(Reason::new("missing"));
        return outcome;
    }
    let requested = opts.tiers.as_ref().and_then(|tiers| tiers.get(&finding.rule_id)).map(String::as_str).unwrap_or("skip");
    let action = if requested == "skip" {
        "skip"
    } else if finding.tier == Tier::Yellow {
        "yellow"
    } else {
        requested
    };
    if action == "skip" {
        outcome.detail = Some(Reason::new("not_selected"));
        return outcome;
    }
    let Some(rule) = rules.get(&finding.rule_id) else {
        outcome.detail = Some(Reason::new("unresolvable"));
        return outcome;
    };
    if patterns_verdict(ctx, &paths_for_rule(rule)).is_err() {
        outcome.status = ApplyStatus::Failed;
        outcome.detail = Some(Reason::new("protected"));
        return outcome;
    }
    let declared = declared_busy(rule);
    if !declared.is_empty() {
        let Some(running) = busy.get() else {
            outcome.detail = Some(Reason::new("listing_unavailable"));
            return outcome;
        };
        let watchers: Vec<&String> = declared
            .iter()
            .filter(|name| running.iter().any(|entry| &entry.name == *name || entry.tools.contains(name.as_str())))
            .collect();
        if !watchers.is_empty() {
            let names = watchers.iter().map(|name| name.as_str()).collect::<Vec<_>>().join(", ");
            outcome.detail = Some(Reason::with("busy_process", &[("names", names)]));
            return outcome;
        }
    }
    if let Some(recheck) = revalidate(ctx, finding, rule, &target) {
        outcome.detail = Some(recheck);
        return outcome;
    }
    if action == "yellow" && !opts.assume_yes && !opts.on_prompt.map(|prompt| prompt(finding)).unwrap_or(false) {
        outcome.detail = Some(Reason::new(if opts.on_prompt.is_some() { "declined" } else { "needs_confirmation" }));
        return outcome;
    }
    let failure = remove(ctx, &target, opts.before_delete);
    outcome.status = if failure.is_some() { ApplyStatus::Failed } else { ApplyStatus::Deleted };
    outcome.bytes = if failure.is_some() { 0 } else { finding.bytes };
    outcome.detail = failure;
    outcome
}

fn declared_busy(rule: &Rule) -> Vec<String> {
    if let Some(list) = &rule.busy_processes {
        return list.iter().map(|name| process_name(name)).collect();
    }
    let native = rule
        .native_command
        .as_deref()
        .and_then(|command| command.split_whitespace().next())
        .map(str::to_lowercase)
        .unwrap_or_default();
    if native.is_empty() {
        return Vec::new();
    }
    vec![process_name(&native)]
}

fn revalidate(ctx: &Ctx, finding: &Finding, rule: &Rule, target: &str) -> Option<Reason> {
    let needs_verify = rule.require_verify.is_some();
    let needs_git = rule.git_clean == Some(true);
    if rule.min_age_days.is_none() && rule.stale_days.is_none() && !needs_verify && !needs_git {
        return None;
    }
    let measured = finding.mtime > 0.0;
    let needs_tree = rule.stale_days.is_some() || (rule.min_age_days.is_some() && measured);
    let tree = if needs_tree { tree_usage(target) } else { None };
    if needs_tree && tree.is_none() {
        return Some(Reason::new("unresolvable"));
    }
    if let Some(tree) = &tree {
        if let Some(floor) = rule.stale_days {
            let age = ((now_ms() - tree.mtime) / DAY).max(0.0);
            if age < floor as f64 {
                return Some(Reason::with("stale_days", &[("age", format!("{age:.1}")), ("min", floor.to_string())]));
            }
        }
        if let Some(floor) = rule.min_age_days {
            if measured && tree.mtime > finding.mtime {
                let age = ((now_ms() - tree.mtime) / DAY).max(0.0);
                if age < floor as f64 {
                    return Some(Reason::with("revalidate_age", &[("age", format!("{age:.1}")), ("min", floor.to_string())]));
                }
            }
        }
    }
    if needs_git {
        let clean = git_clean(target);
        if !clean.ok {
            return Some(Reason::with("revalidate_verify", &[("cause", clean.cause.unwrap_or_else(|| "unknown".to_string()))]));
        }
    }
    if needs_verify {
        let verdict = verify(ctx, rule, target, true);
        if !verdict.ok {
            return Some(Reason::with("revalidate_verify", &[("cause", verdict.cause.unwrap_or_else(|| "unknown".to_string()))]));
        }
    }
    None
}

fn refusal(ctx: &Ctx, path: &str) -> Option<Reason> {
    let full = resolve(path);
    if is_red(&full) {
        return Some(Reason::new("red_list"));
    }
    if is_home_or_ancestor(ctx, &full) {
        return Some(Reason::new("home"));
    }
    if full == path_root(&full) {
        return Some(Reason::new("root"));
    }
    None
}

pub(crate) fn delete_tree(path: &str) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(err) if is_not_found(&err) => Ok(()),
        Err(err) => Err(err),
    }
}

fn remove(ctx: &Ctx, path: &str, before_delete: Option<&dyn Fn()>) -> Option<Reason> {
    let target = resolve(path);
    let first = match real_guard(ctx, &target) {
        RealGuard::Refused(reason) => return Some(Reason::new(refusal_code(reason))),
        RealGuard::Real(real) => real,
    };
    if let Some(hook) = before_delete {
        hook();
    }
    let attempts = if cfg!(windows) { 4 } else { 1 };
    for attempt in 1..=attempts {
        match real_guard(ctx, &target) {
            RealGuard::Refused(reason) => return Some(Reason::new(refusal_code(reason))),
            RealGuard::Real(again) if again != first => return Some(Reason::new(refusal_code(Refusal::Changed))),
            RealGuard::Real(_) => {}
        }
        match delete_tree(&target) {
            Ok(()) => return None,
            Err(err) => {
                let code = errno_code(&err);
                if attempt == attempts || !RETRYABLE.contains(&code.as_str()) {
                    return Some(Reason::with("io_error", &[("code", code), ("message", err.to_string())]));
                }
                std::thread::sleep(std::time::Duration::from_millis(200 * 2u64.pow(attempt)));
            }
        }
    }
    None
}
