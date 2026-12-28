use crate::guard::{RealGuard, Refusal, is_home_or_ancestor, real_guard};
use crate::render::describe_reason;
use crate::types::Finding;
use crate::util::{Ctx, js_fixed, path_root, resolve};

pub const MAX_AGENT_DELETE_BYTES: u64 = 50 * 1024 * 1024 * 1024;

pub fn permitted_tiers(tier: &str) -> Vec<&'static str> {
    if tier == "yellow" { vec!["green", "yellow"] } else { vec!["green"] }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    let units = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let rounded = if unit == 0 || value >= 100.0 { format!("{}", value.round() as u64) } else { js_fixed(value, 1) };
    format!("{rounded} {}", units[unit])
}

pub fn display_path(home: &str, path: &str) -> String {
    if home.is_empty() {
        return path.to_string();
    }
    let shown = path.replace(home, "~");
    if shown.is_empty() { path.to_string() } else { shown }
}

pub fn note_text(finding: &Finding) -> String {
    finding.note.iter().map(describe_reason).collect::<Vec<_>>().join(", ")
}

pub fn assert_agent_can_delete(rule_ids: &[String], confirm: bool) -> Result<(), String> {
    if rule_ids.is_empty() {
        return Err(
            "apply needs at least one rule id. Call scan first, then pass rule_ids from its result, for example rule_ids: [\"npm.cacache\"]."
                .to_string(),
        );
    }
    if !confirm {
        return Err("Refusing to delete: confirm is not exactly true, so this call is a refusal and nothing was removed. \
Show the user the plan from this response, then re-send the identical request with confirm: true ONLY \
after the user has approved that exact byte count. Never set confirm on your own initiative."
            .to_string());
    }
    Ok(())
}

pub fn assert_no_unknown_rules(rule_ids: &[String], known: &[String]) -> Result<(), String> {
    let unknown: Vec<&str> = rule_ids.iter().filter(|id| !known.contains(id)).map(String::as_str).collect();
    if unknown.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Unknown rule id(s): {}. Call list_rules for the valid ids, or scan to see what exists on this machine.",
        unknown.join(", ")
    ))
}

pub fn assert_tier_permitted(finding: &Finding, tier: &str) -> Result<(), String> {
    let permitted = permitted_tiers(tier);
    if permitted.contains(&finding.tier.name()) {
        return Ok(());
    }
    Err(format!(
        "{} at {} is tier {}, but this call permits only {}. Re-send with tier: \"yellow\" only if the user explicitly approves yellow items. Red items can never be deleted.",
        finding.rule_id,
        finding.path,
        finding.tier.name(),
        permitted.join("/")
    ))
}

pub fn assert_path_deletable(ctx: &Ctx, finding: &Finding) -> Result<(), String> {
    if let RealGuard::Refused(reason) = real_guard(ctx, &finding.path) {
        return Err(match reason {
            Refusal::Red => format!(
                "{} matches the permanent red blocklist (Keychain, Mail, iCloud, git internals, Documents, Desktop, Pictures, SQLite WAL). This guard is hard-coded and cannot be disabled by any parameter.",
                finding.path
            ),
            Refusal::Protected => format!("{} is HOME, a parent of HOME or the filesystem root.", finding.path),
            Refusal::Symlinked => format!("{} is reached through a symlinked directory, so its real target cannot be trusted.", finding.path),
            _ => format!("{} could not be resolved to a real path.", finding.path),
        });
    }
    let full = resolve(&finding.path);
    if is_home_or_ancestor(ctx, &full) {
        return Err(format!("{} is HOME or a parent of HOME.", finding.path));
    }
    if full == path_root(&full) {
        return Err(format!("{} is the filesystem root.", finding.path));
    }
    Ok(())
}

pub fn assert_not_blocked(finding: &Finding) -> Result<(), String> {
    if !finding.blocked {
        return Ok(());
    }
    let causes = note_text(finding);
    let causes = if causes.is_empty() { "verification failed".to_string() } else { causes };
    Err(format!(
        "{} at {} FAILED verification, so it is hard-blocked: {causes}. Scan again and let the user resolve the cause before asking to delete anything here. Nothing is deleted on a failed verification.",
        finding.rule_id, finding.path
    ))
}

pub fn assert_within_agent_cap(findings: &[&Finding], allow_large: bool) -> Result<u64, String> {
    let bytes: u64 = findings.iter().map(|finding| finding.bytes).sum();
    if allow_large || bytes <= MAX_AGENT_DELETE_BYTES {
        return Ok(bytes);
    }
    Err(format!(
        "Refusing to delete {}: over the hard agent cap of {}. Split the request into smaller batches of rule_ids, or ask the user to approve passing allow_large: true.",
        format_bytes(bytes),
        format_bytes(MAX_AGENT_DELETE_BYTES)
    ))
}

pub fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let length = |text: &str| text.chars().count();
    let cell = |row: &Vec<String>, index: usize| row.get(index).cloned().unwrap_or_default();
    let widths: Vec<usize> = head
        .iter()
        .enumerate()
        .map(|(index, label)| rows.iter().map(|row| length(&cell(row, index))).fold(length(label).max(1), usize::max))
        .collect();
    let line = |cells: Vec<String>| -> String {
        let padded: Vec<String> =
            cells.iter().enumerate().map(|(index, text)| format!("{text}{}", " ".repeat(widths[index].saturating_sub(length(text))))).collect();
        padded.join("  ").trim_end().to_string()
    };
    let header: Vec<String> = head.iter().map(|label| label.to_string()).collect();
    let rule: Vec<String> = widths.iter().map(|width| "-".repeat(*width)).collect();
    let mut lines = vec![line(header), line(rule)];
    for row in rows {
        lines.push(line((0..head.len()).map(|index| cell(row, index)).collect()));
    }
    lines.join("\n")
}
