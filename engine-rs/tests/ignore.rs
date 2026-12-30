mod common;
use common::*;
use dustless::apply::{Options, apply};
use dustless::ignore::{IgnoreEntry, add_ignore, ignore_path, is_ignored, load_ignores, normalize_ignore_path, remove_ignore};
use dustless::scan::{ScanOptions, scan};
use dustless::types::*;

fn entry(rule: &str, path: &str) -> IgnoreEntry {
    IgnoreEntry { rule_id: rule.to_string(), path: path.to_string() }
}

fn write_ignore(sb: &Sandbox, body: &str) {
    let file = ignore_path(&sb.ctx);
    std::fs::create_dir_all(std::path::Path::new(&file).parent().unwrap()).unwrap();
    std::fs::write(file, body).unwrap();
}

#[test]
fn normalizing_expands_tilde_and_drops_the_trailing_slash() {
    let sb = sandbox();
    assert_eq!(normalize_ignore_path(&sb.ctx, "~/proj/cache/"), format!("{}/proj/cache", sb.ctx.home));
    assert_eq!(normalize_ignore_path(&sb.ctx, " ~/a/../b "), format!("{}/b", sb.ctx.home));
}

#[test]
fn an_entry_covers_its_path_and_everything_below_for_its_own_rule_only() {
    let entries = vec![entry("r.one", "/h/proj/node_modules")];
    assert!(is_ignored(&entries, "r.one", "/h/proj/node_modules"));
    assert!(is_ignored(&entries, "r.one", "/h/proj/node_modules/.cache"));
    assert!(!is_ignored(&entries, "r.one", "/h/proj/node_modules2"));
    assert!(!is_ignored(&entries, "r.one", "/h/proj"));
    assert!(!is_ignored(&entries, "r.two", "/h/proj/node_modules"));
}

#[test]
fn a_missing_file_is_empty_and_a_malformed_one_names_the_file() {
    let sb = sandbox();
    assert!(load_ignores(&sb.ctx).unwrap().is_empty());
    for body in ["not json", "{}", r#"[{"ruleId":"a"}]"#, r#"[{"ruleId":"","path":"/x"}]"#] {
        write_ignore(&sb, body);
        assert!(load_ignores(&sb.ctx).unwrap_err().contains("ignore.json"), "{body}");
    }
}

#[test]
fn add_validates_is_idempotent_and_keeps_the_file_sorted() {
    let sb = sandbox();
    sb.rules_for("test.cache", "green", &sb.home_path("x"));
    let inside = sb.home_path("proj/cache");
    assert_eq!(add_ignore(&sb.ctx, "no.such", &inside).unwrap_err(), "không có rule \"no.such\"");
    assert!(add_ignore(&sb.ctx, "test.cache", &sb.path("elsewhere")).unwrap_err().contains("$HOME"));
    assert!(add_ignore(&sb.ctx, "test.cache", &sb.ctx.home).unwrap_err().contains("$HOME"));
    assert!(add_ignore(&sb.ctx, "test.cache", &sb.home_path("Documents/x")).unwrap_err().contains("danh sách đỏ"));
    assert!(!std::path::Path::new(&ignore_path(&sb.ctx)).exists());

    assert!(add_ignore(&sb.ctx, "test.cache", &inside).unwrap().1);
    assert!(!add_ignore(&sb.ctx, "test.cache", &format!("{inside}/")).unwrap().1);
    add_ignore(&sb.ctx, "npm.cacache", &inside).unwrap();
    let stored: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(ignore_path(&sb.ctx)).unwrap()).unwrap();
    assert_eq!(stored, serde_json::json!([{ "ruleId": "npm.cacache", "path": inside }, { "ruleId": "test.cache", "path": inside }]));

    assert!(remove_ignore(&sb.ctx, "test.cache", &inside).unwrap().1);
    assert!(!remove_ignore(&sb.ctx, "test.cache", &inside).unwrap().1);
    assert!(remove_ignore(&sb.ctx, "npm.cacache", &inside).unwrap().1);
    assert!(load_ignores(&sb.ctx).unwrap().is_empty());
}

#[test]
fn scan_drops_ignored_findings_and_counts_them() {
    let sb = sandbox();
    let kept = sb.home_path("kept");
    let skipped = sb.home_path("skipped");
    sb.write_home("kept/f", 4096);
    sb.write_home("skipped/f", 4096);
    sb.rules(&format!(
        "- id: test.cache\n  tier: green\n  desc: x\n  recoveryLabel: download\n  paths: {{ all: [{}, {}] }}\n",
        serde_json::to_string(&kept).unwrap(),
        serde_json::to_string(&skipped).unwrap()
    ));
    write_ignore(&sb, &serde_json::json!([{ "ruleId": "test.cache", "path": skipped }]).to_string());
    let options = ScanOptions { roots: Some(vec![sb.ctx.home.clone()]), min_bytes: 0 };
    let report = scan(&sb.ctx, &options).unwrap();
    let paths: Vec<&str> = report.findings.iter().filter(|f| f.rule_id == "test.cache").map(|f| f.path.as_str()).collect();
    assert_eq!(paths, vec![kept.as_str()]);
    assert_eq!(report.ignored_count, 1);
    write_ignore(&sb, "[]");
    let open = scan(&sb.ctx, &options).unwrap();
    assert_eq!(open.findings.iter().filter(|f| f.rule_id == "test.cache").count(), 2);
    assert_eq!(open.ignored_count, 0);
}

#[test]
fn apply_skips_an_ignored_finding_it_is_handed_and_keeps_the_payload() {
    let sb = sandbox();
    let dir = sb.home_path("handed");
    sb.write_home("handed/f", 7);
    sb.rules_for("test.cache", "green", &dir);
    write_ignore(&sb, &serde_json::json!([{ "ruleId": "test.cache", "path": sb.ctx.home }]).to_string());
    let options = Options { tiers: choices("test.cache", "green"), assume_yes: true, ..Options::default() };
    let result = apply(&sb.ctx, &report(vec![finding("test.cache", &dir, Tier::Green, 7)]), &options).unwrap();
    assert_eq!(result.outcomes[0].status, ApplyStatus::Skipped);
    assert_eq!(result.outcomes[0].detail.as_ref().unwrap().code, "ignored");
    assert_eq!(result.deleted_bytes, 0);
    assert!(exists(&dir));
}

#[test]
fn the_cli_adds_lists_and_removes_with_json() {
    let sb = sandbox();
    sb.rules_for("test.cache", "green", &sb.home_path("x"));
    let path = sb.home_path("proj/cache");
    let added = json(&sb.cli(&["ignore", "add", "test.cache", &path, "--json"]));
    assert_eq!(added, serde_json::json!({ "schemaVersion": 2, "changed": true, "entry": { "ruleId": "test.cache", "path": path } }));
    assert_eq!(json(&sb.cli(&["ignore", "add", "test.cache", &path, "--json"]))["changed"], false);
    let listed = json(&sb.cli(&["ignore", "list", "--json"]));
    assert_eq!(listed["entries"], serde_json::json!([{ "ruleId": "test.cache", "path": path, "desc": "x" }]));
    let refused = sb.cli(&["ignore", "add", "no.such", &path, "--json"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(json(&refused)["error"].as_str().unwrap().contains("no.such"));
    assert_eq!(json(&sb.cli(&["ignore", "remove", "test.cache", &path, "--json"]))["changed"], true);
    assert!(String::from_utf8_lossy(&sb.cli(&["ignore", "list"]).stdout).contains("Danh sách bỏ qua trống."));
    assert_eq!(sb.cli(&["ignore", "add", "test.cache"]).status.code(), Some(1));
}
