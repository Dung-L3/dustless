use crate::netops::{NET_COMMAND_ALLOWLIST, NetInfo, OPS, Op, Step, build_steps, inspect};
use crate::runner::{Runner, needs_consent};
use crate::sudoers::{Privilege, privilege, sudoers_arg, sudoers_path};
use regex_lite::Regex;
use serde::Serialize;

pub const NET_PRIVILEGE_PATH: &str = "/etc/sudoers.d/dustless-net";

const PRIVILEGE_HINT: &str = "cần một lần cài quy tắc sudo giới hạn trong app Dustless (bước “ghi nhớ quyền”), hoặc chạy lại bằng sudo";

#[derive(Clone, Debug, Serialize)]
pub struct NetOutcome {
    pub op: String,
    pub status: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetReport {
    pub platform: String,
    pub iface: Option<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
    pub solo_route: bool,
    pub outcomes: Vec<NetOutcome>,
}

#[derive(Default)]
pub struct NetFlags {
    pub advanced: bool,
    pub flush_dns: bool,
    pub reset_dns: bool,
    pub renew_dhcp: bool,
    pub clear_arp: bool,
    pub reset_mtu: bool,
    pub flush_routing: bool,
}

pub struct NetOptions<'a> {
    pub ops: Option<Vec<String>>,
    pub dry_run: bool,
    pub force: bool,
    pub platform: &'a str,
}

pub fn select_ops(flags: &NetFlags) -> Option<Vec<String>> {
    let named: Vec<String> = [
        (flags.flush_dns, "flush-dns"),
        (flags.reset_dns, "reset-dns"),
        (flags.renew_dhcp, "renew-dhcp"),
        (flags.clear_arp, "clear-arp"),
        (flags.reset_mtu, "reset-mtu"),
        (flags.flush_routing, "flush-routing"),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, id)| id.to_string())
    .collect();
    if !named.is_empty() {
        return Some(named);
    }
    if flags.advanced { Some(Vec::new()) } else { None }
}

pub fn net_exit_code(outcomes: &[NetOutcome]) -> i32 {
    if outcomes.iter().any(|o| o.status == "refused" || o.status == "failed") { 1 } else { 0 }
}

fn outcome(op: &str, status: &str, detail: String, before: Option<String>) -> NetOutcome {
    NetOutcome { op: op.to_string(), status: status.to_string(), detail, before, after: None }
}

pub fn net(opts: &NetOptions, run: Runner, root: &dyn Fn() -> bool) -> NetReport {
    let info = inspect(opts.platform, run);
    let ops = opts.ops.clone().unwrap_or_else(|| vec!["flush-dns".to_string()]);
    let outcomes = ops.iter().map(|id| run_op(id, opts, &info, run, root)).collect();
    NetReport {
        platform: opts.platform.to_string(),
        iface: info.iface,
        gateway: info.gateway,
        dns: info.dns,
        solo_route: info.solo_route,
        outcomes,
    }
}

fn run_op(id: &str, opts: &NetOptions, info: &NetInfo, run: Runner, root: &dyn Fn() -> bool) -> NetOutcome {
    let Some(meta) = OPS.iter().find(|op| op.id == id) else {
        return outcome(id, "not-applicable", format!("unknown operation \"{id}\""), None);
    };
    let steps = build_steps(id, info, opts.platform);
    if steps.is_empty() {
        return outcome(id, "not-applicable", not_applicable_note(id, opts.platform), None);
    }
    let before = before_value(id, info, run, opts.platform);
    if meta.targets_interface && info.iface.is_none() {
        return outcome(id, "refused", "no active interface found".to_string(), before);
    }
    if opts.dry_run {
        let current = before.as_ref().map(|b| format!(" (currently {b})")).unwrap_or_default();
        return outcome(id, "skipped", format!("would {}{current}", meta.label), before);
    }
    if !meta.advanced {
        return flush_dns(&steps, run);
    }
    if solo_refusal(meta, info, opts) {
        let detail = format!("{} is the only route to the network; pass --force to override", info.iface.as_deref().unwrap_or(""));
        return outcome(id, "refused", detail, before);
    }
    execute(id, &steps, before, run, !root())
}

fn solo_refusal(meta: &Op, info: &NetInfo, opts: &NetOptions) -> bool {
    meta.targets_interface && meta.can_interrupt && info.solo_route && !opts.force
}

fn before_value(id: &str, info: &NetInfo, run: Runner, platform: &str) -> Option<String> {
    match id {
        "reset-dns" => Some(if info.dns.is_empty() { "no DNS servers set".to_string() } else { info.dns.join(", ") }),
        "renew-dhcp" => Some(format!("interface {}", info.iface.as_deref().unwrap_or("unknown"))),
        "reset-mtu" => Some(current_mtu(info, run, platform)),
        _ => None,
    }
}

fn current_mtu(info: &NetInfo, run: Runner, platform: &str) -> String {
    if platform != "mac" {
        return "unknown".to_string();
    }
    let res = run("networksetup", &["-getMTU", &info.service]);
    Regex::new(r"(\d+)")
        .ok()
        .and_then(|re| re.captures(&res.out).and_then(|c| c.get(1)).map(|m| m.as_str().to_string()))
        .unwrap_or_else(|| "unknown".to_string())
}

fn refs(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

fn flush_dns(steps: &[Step], run: Runner) -> NetOutcome {
    let results: Vec<(&Step, bool, String)> = steps
        .iter()
        .map(|step| {
            let res = run(&step.cmd, &refs(&step.args));
            (step, res.ok, res.err.trim().to_string())
        })
        .collect();
    let failed: Vec<&(&Step, bool, String)> = results.iter().filter(|r| !r.1).collect();
    if failed.len() == results.len() {
        let detail = match failed.first() {
            Some(first) if !first.2.is_empty() => first.2.clone(),
            Some(first) => format!("{} failed", first.0.cmd),
            None => "flush failed".to_string(),
        };
        return outcome("flush-dns", "failed", detail, None);
    }
    let skipped: Vec<&str> = failed.iter().map(|r| r.0.cmd.as_str()).collect();
    let detail =
        if skipped.is_empty() { "DNS cache flushed".to_string() } else { format!("DNS cache flushed ({} skipped: needs root)", skipped.join(", ")) };
    outcome("flush-dns", "ran", detail, None)
}

fn execute(id: &str, steps: &[Step], before: Option<String>, run: Runner, escalate: bool) -> NetOutcome {
    let mut failure = String::new();
    for step in steps {
        let res = if escalate {
            let mut args = vec!["-n", step.cmd.as_str()];
            args.extend(refs(&step.args));
            run("sudo", &args)
        } else {
            run(&step.cmd, &refs(&step.args))
        };
        if !res.ok && failure.is_empty() {
            let err = res.err.trim();
            failure = if err.is_empty() { format!("{} failed (exit {})", step.cmd, res.code) } else { err.to_string() };
        }
    }
    if !failure.is_empty() {
        let consent = escalate && needs_consent(&failure);
        let detail = if consent { PRIVILEGE_HINT.to_string() } else { failure };
        return outcome(id, if consent { "refused" } else { "failed" }, detail, before);
    }
    NetOutcome { op: id.to_string(), status: "ran".to_string(), detail: ran_detail(id).to_string(), before, after: after_value(id) }
}

fn ran_detail(id: &str) -> &'static str {
    match id {
        "flush-dns" => "DNS cache flushed",
        "reset-dns" => "DNS servers reset to DHCP-provided values",
        "renew-dhcp" => "DHCP lease renewed",
        "clear-arp" => "ARP cache cleared; neighbours re-learn automatically",
        "reset-mtu" => "MTU reset to the default (1500)",
        _ => "route cache flushed",
    }
}

fn after_value(id: &str) -> Option<String> {
    match id {
        "reset-dns" => Some("DHCP-provided values".to_string()),
        "reset-mtu" => Some("1500 (default)".to_string()),
        _ => None,
    }
}

fn not_applicable_note(id: &str, platform: &str) -> String {
    if id == "flush-routing" {
        if platform == "mac" {
            return "no route cache to flush on macOS; `route flush` would drop every route including the default, so it is refused by design".to_string();
        }
        return "no route cache to flush on Windows; `route -f` clears the whole routing table, so it is refused by design".to_string();
    }
    "not available on this platform".to_string()
}

fn sudoers_step(step: &Step) -> Result<String, String> {
    let cmd = sudoers_path(&step.cmd, &NET_COMMAND_ALLOWLIST)?;
    let mut parts = vec![cmd];
    for arg in &step.args {
        parts.push(sudoers_arg(arg)?);
    }
    Ok(parts.join(" "))
}

pub fn net_privilege(user: &str, steps: &[Step]) -> Result<Privilege, String> {
    let allowed = steps.iter().map(sudoers_step).collect::<Result<Vec<_>, _>>()?;
    privilege(user, NET_PRIVILEGE_PATH, allowed)
}
