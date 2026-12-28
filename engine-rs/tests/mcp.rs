mod common;
use common::*;
use dustless::mcp::Core;
use dustless::mcp::safety::*;
use dustless::mcp::server::{PROTOCOL_VERSION, handle_rpc};
use dustless::mcp::tools::Tools;
use dustless::ojson::render;
use dustless::types::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;

const GIB: u64 = 1024 * 1024 * 1024;

struct Fake {
    rules: Vec<Rule>,
    findings: Vec<Finding>,
    deleted: RefCell<Vec<Vec<String>>>,
    scans: RefCell<Vec<(Option<Vec<String>>, u64)>>,
    tiers: RefCell<Vec<HashMap<String, String>>>,
}

fn rule(id: &str, path: &str) -> Rule {
    serde_json::from_value(json!({ "id": id, "tier": "green", "desc": format!("{id} rule"), "paths": { "all": path } })).unwrap()
}

impl Fake {
    fn new(findings: Vec<Finding>) -> Fake {
        Fake {
            rules: vec![rule("npm.cacache", "~/.npm/_cacache"), rule("gradle.version_cache", "~/.gradle/caches/*"), rule("constructor", "~/.cache/constructor")],
            findings,
            deleted: RefCell::new(Vec::new()),
            scans: RefCell::new(Vec::new()),
            tiers: RefCell::new(Vec::new()),
        }
    }
}

impl Core for Fake {
    fn scan(&self, roots: Option<Vec<String>>, min_bytes: u64) -> Result<ScanReport, String> {
        self.scans.borrow_mut().push((roots, min_bytes));
        let mut base = report(self.findings.clone());
        base.free_before = 100 * GIB;
        Ok(base)
    }

    fn apply(&self, report: &ScanReport, tiers: HashMap<String, String>) -> Result<ApplyReport, String> {
        self.deleted.borrow_mut().push(report.findings.iter().map(|f| f.path.clone()).collect());
        self.tiers.borrow_mut().push(tiers);
        Ok(ApplyReport {
            schema_version: SCHEMA_VERSION,
            outcomes: report
                .findings
                .iter()
                .map(|f| ApplyOutcome { rule_id: f.rule_id.clone(), tier: f.tier, path: f.path.clone(), status: ApplyStatus::Deleted, bytes: f.bytes, detail: None })
                .collect(),
            deleted_bytes: 0,
            freed: 0,
            free_before: 0,
            free_after: 0,
            elapsed_ms: 1,
        })
    }

    fn load_rules(&self) -> Result<Vec<Rule>, String> {
        Ok(self.rules.clone())
    }

    fn free_space(&self, _path: &str) -> u64 {
        100 * GIB
    }
}

fn rpc(sb: &Sandbox, fake: &Fake, request: Value) -> Value {
    let tools = Tools { core: fake, ctx: &sb.ctx };
    let line = render(&handle_rpc(&request, &tools).expect("expected a response"));
    serde_json::from_str(&line).unwrap()
}

fn call(sb: &Sandbox, fake: &Fake, name: &str, args: Value) -> Value {
    rpc(sb, fake, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } }))
}

fn text_of(reply: &Value) -> String {
    reply["result"]["content"][0]["text"].as_str().unwrap_or("").to_string()
}

fn is_error(reply: &Value) -> bool {
    reply["result"]["isError"].as_bool().unwrap_or(false)
}

fn cache(sb: &Sandbox, name: &str, bytes: u64) -> Finding {
    finding("npm.cacache", &sb.path(name), Tier::Green, bytes)
}

#[test]
fn initialize_advertises_a_protocol_version_and_server_info() {
    let sb = sandbox();
    let fake = Fake::new(vec![]);
    let reply = rpc(&sb, &fake, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": PROTOCOL_VERSION } }));
    assert_eq!(reply["jsonrpc"], "2.0");
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["result"]["protocolVersion"], PROTOCOL_VERSION);
    assert_eq!(reply["result"]["serverInfo"], json!({ "name": "dustless", "version": dustless::cli::version() }));
    assert!(reply["result"]["capabilities"].get("tools").is_some());
    let fallback = rpc(&sb, &fake, json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": { "protocolVersion": "1999-01-01" } }));
    assert_eq!(fallback["result"]["protocolVersion"], PROTOCOL_VERSION);
}

#[test]
fn unknown_methods_malformed_payloads_notifications_and_ping() {
    let sb = sandbox();
    let fake = Fake::new(vec![]);
    let unknown = rpc(&sb, &fake, json!({ "jsonrpc": "2.0", "id": 3, "method": "does/not/exist" }));
    assert_eq!(unknown["error"]["code"], -32601);
    assert!(unknown.get("result").is_none());
    for bad in [Value::Null, json!([1, 2]), json!("nope"), json!({ "id": 4 }), json!({ "jsonrpc": "2.0", "id": 5, "method": "" })] {
        assert_eq!(rpc(&sb, &fake, bad)["error"]["code"], -32600);
    }
    let tools = Tools { core: &fake, ctx: &sb.ctx };
    assert!(handle_rpc(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), &tools).is_none());
    assert_eq!(rpc(&sb, &fake, json!({ "jsonrpc": "2.0", "id": 6, "method": "ping" }))["result"], json!({}));
}

#[test]
fn every_tool_has_a_usable_name_description_and_schema() {
    let sb = sandbox();
    let reply = rpc(&sb, &Fake::new(vec![]), json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/list" }));
    let tools = reply["result"]["tools"].as_array().unwrap();
    let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort();
    assert_eq!(names, vec!["apply", "doctor", "free_space", "list_rules", "scan"]);
    for tool in tools {
        assert!(tool["description"].as_str().unwrap().len() > 80);
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object");
        assert!(schema["required"].is_array());
        for (name, property) in schema["properties"].as_object().unwrap() {
            assert!(property.get("type").is_some());
            assert!(property["description"].is_string());
            assert!(property.as_object().unwrap().len() > 1);
            assert!(!name.is_empty());
        }
    }
}

#[test]
fn scan_options_omit_empty_roots_and_filter_by_rule_id() {
    let sb = sandbox();
    let fake = Fake::new(vec![cache(&sb, "npm-cache", 2 * GIB)]);
    call(&sb, &fake, "scan", json!({}));
    call(&sb, &fake, "scan", json!({ "roots": [], "min_bytes": 5 }));
    call(&sb, &fake, "scan", json!({ "roots": ["/tmp/x"] }));
    assert_eq!(*fake.scans.borrow(), vec![(None, 0), (None, 5), (Some(vec!["/tmp/x".to_string()]), 0)]);
    let hit = call(&sb, &fake, "scan", json!({ "rule_id": "npm.cacache" }));
    assert!(!is_error(&hit));
    assert!(text_of(&hit).contains("npm.cacache"));
    let miss = call(&sb, &fake, "scan", json!({ "rule_id": "nope" }));
    assert!(is_error(&miss));
    assert!(text_of(&miss).contains("list_rules"));
}

#[test]
fn blocked_findings_are_counted_as_blocked_and_not_reclaimable() {
    let sb = sandbox();
    let note = vec![Reason::with("verify_failed", &[("cause", "unknown".to_string())])];
    let mut yellow = finding("gradle.version_cache", &sb.path("g1"), Tier::Yellow, GIB);
    yellow.blocked = true;
    yellow.note = note.clone();
    let mut green = finding("gradle.version_cache", &sb.path("g2"), Tier::Green, GIB / 2);
    green.blocked = true;
    green.note = note;
    let fake = Fake::new(vec![cache(&sb, "npm-cache", 2 * GIB), yellow, green]);
    let reply = call(&sb, &fake, "scan", json!({}));
    let structured = &reply["result"]["structuredContent"];
    assert_eq!(structured["totals"]["green"], json!({ "count": 1, "bytes": 2 * GIB }));
    assert_eq!(structured["totals"]["yellow"], json!({ "count": 0, "bytes": 0 }));
    assert_eq!(structured["totals"]["blocked"], json!({ "count": 2, "bytes": GIB + GIB / 2 }));
    assert_eq!(structured["reclaimable"], 2 * GIB);
    assert!(!text_of(&reply).contains("[object Object]"));
    let rules = structured["rules"].as_array().unwrap();
    let gradle = rules.iter().find(|r| r["rule_id"] == "gradle.version_cache").unwrap();
    assert_eq!(gradle["note"], "KHÔNG XÓA: unknown | KHÔNG XÓA: unknown");
}

#[test]
fn apply_without_confirm_deletes_nothing_and_refuses_clearly() {
    let sb = sandbox();
    let fake = Fake::new(vec![cache(&sb, "npm-cache", 2 * GIB)]);
    let reply = call(&sb, &fake, "apply", json!({ "rule_ids": ["npm.cacache"] }));
    assert!(is_error(&reply));
    assert!(fake.deleted.borrow().is_empty());
    assert!(text_of(&reply).contains("REFUSED"));
    assert!(text_of(&reply).contains("confirm is not exactly true"));
}

#[test]
fn apply_with_confirm_reaches_the_engine_with_green_tiers() {
    let sb = sandbox();
    let path = sb.path("npm-cache");
    let fake = Fake::new(vec![cache(&sb, "npm-cache", 2 * GIB)]);
    let reply = call(&sb, &fake, "apply", json!({ "rule_ids": ["npm.cacache"], "confirm": true }));
    assert!(!is_error(&reply));
    assert_eq!(*fake.deleted.borrow(), vec![vec![path]]);
    assert_eq!(fake.tiers.borrow()[0], HashMap::from([("npm.cacache".to_string(), "green".to_string())]));
    assert_eq!(reply["result"]["structuredContent"]["deleted"][0]["rule_id"], "npm.cacache");
}

#[test]
fn an_unknown_rule_id_refuses_the_whole_batch_by_name() {
    let sb = sandbox();
    let fake = Fake::new(vec![cache(&sb, "npm-cache", 2 * GIB)]);
    let reply = call(&sb, &fake, "apply", json!({ "rule_ids": ["npm.cacache", "made.up"], "confirm": true }));
    assert!(is_error(&reply));
    assert!(text_of(&reply).contains("made.up"));
    assert!(fake.deleted.borrow().is_empty());
}

#[test]
fn a_red_path_is_refused_even_with_confirm_and_allow_large() {
    let sb = sandbox();
    let fake = Fake::new(vec![finding("gradle.version_cache", "/Users/me/Documents/gradle", Tier::Green, 2 * GIB)]);
    let reply = call(&sb, &fake, "apply", json!({ "rule_ids": ["gradle.version_cache"], "confirm": true, "allow_large": true }));
    assert!(is_error(&reply));
    assert!(text_of(&reply).contains("red blocklist"));
    assert!(fake.deleted.borrow().is_empty());
}

#[test]
fn a_blocked_finding_is_refused_with_its_causes() {
    let sb = sandbox();
    let mut blocked = cache(&sb, "npm-cache", GIB);
    blocked.blocked = true;
    blocked.note = vec![Reason::with("verify_failed", &[("cause", "git_dirty".to_string())])];
    let fake = Fake::new(vec![blocked]);
    let reply = call(&sb, &fake, "apply", json!({ "rule_ids": ["npm.cacache"], "confirm": true }));
    assert!(is_error(&reply));
    assert!(text_of(&reply).contains("git_dirty"));
    assert!(!text_of(&reply).contains("[object Object]"));
    assert!(fake.deleted.borrow().is_empty());
}

#[test]
fn a_yellow_finding_needs_tier_yellow() {
    let sb = sandbox();
    let mut yellow = cache(&sb, "npm-cache", 2 * GIB);
    yellow.tier = Tier::Yellow;
    let fake = Fake::new(vec![yellow]);
    let denied = call(&sb, &fake, "apply", json!({ "rule_ids": ["npm.cacache"], "confirm": true }));
    assert!(is_error(&denied));
    assert!(text_of(&denied).contains("permits only green"));
    assert!(fake.deleted.borrow().is_empty());
    let allowed = call(&sb, &fake, "apply", json!({ "rule_ids": ["npm.cacache"], "tier": "yellow", "confirm": true }));
    assert!(!is_error(&allowed));
    assert_eq!(fake.deleted.borrow().len(), 1);
}

#[test]
fn a_rule_with_green_and_yellow_findings_is_sent_as_yellow() {
    let sb = sandbox();
    let mut yellow = cache(&sb, "npm-cache-yellow", 2 * GIB);
    yellow.tier = Tier::Yellow;
    let fake = Fake::new(vec![yellow, cache(&sb, "npm-cache", 2 * GIB)]);
    let reply = call(&sb, &fake, "apply", json!({ "rule_ids": ["npm.cacache"], "tier": "yellow", "confirm": true }));
    assert!(!is_error(&reply));
    assert_eq!(fake.tiers.borrow()[0], HashMap::from([("npm.cacache".to_string(), "yellow".to_string())]));
}

#[test]
fn a_rule_id_shaped_like_a_prototype_member_keeps_its_own_tier() {
    let sb = sandbox();
    let fake = Fake::new(vec![finding("constructor", &sb.path("proto-cache"), Tier::Green, 2 * GIB)]);
    let reply = call(&sb, &fake, "apply", json!({ "rule_ids": ["constructor"], "confirm": true }));
    assert!(!is_error(&reply));
    assert_eq!(fake.tiers.borrow()[0], HashMap::from([("constructor".to_string(), "green".to_string())]));
}

#[test]
fn the_confirm_gate_and_the_cap_are_enforced() {
    let ids = vec!["npm.cacache".to_string()];
    assert!(assert_agent_can_delete(&ids, false).unwrap_err().contains("confirm is not exactly true"));
    assert!(assert_agent_can_delete(&[], true).unwrap_err().contains("at least one rule id"));
    assert!(assert_agent_can_delete(&ids, true).is_ok());
    let sb = sandbox();
    let huge = cache(&sb, "npm-cache", MAX_AGENT_DELETE_BYTES + 1);
    assert!(assert_within_agent_cap(&[&huge], false).unwrap_err().contains("hard agent cap"));
    assert_eq!(assert_within_agent_cap(&[&huge], true), Ok(MAX_AGENT_DELETE_BYTES + 1));
    let edge = cache(&sb, "npm-cache", MAX_AGENT_DELETE_BYTES);
    assert_eq!(assert_within_agent_cap(&[&edge], false), Ok(MAX_AGENT_DELETE_BYTES));
}

#[test]
fn an_over_cap_apply_is_refused_before_the_engine_runs() {
    let sb = sandbox();
    let fake = Fake::new(vec![cache(&sb, "npm-cache", 60 * GIB)]);
    let reply = call(&sb, &fake, "apply", json!({ "rule_ids": ["npm.cacache"], "confirm": true }));
    assert!(is_error(&reply));
    assert!(text_of(&reply).contains("hard agent cap"));
    assert!(fake.deleted.borrow().is_empty());
}

#[test]
fn the_red_guard_blocks_protected_paths() {
    let sb = sandbox();
    let pictures = finding("x", "/Users/me/Pictures/x", Tier::Green, 1);
    assert!(assert_path_deletable(&sb.ctx, &pictures).unwrap_err().contains("red blocklist"));
    assert!(assert_path_deletable(&sb.ctx, &cache(&sb, "npm-cache", 1)).is_ok());
    let home = finding("x", &sb.ctx.home, Tier::Green, 1);
    assert!(assert_path_deletable(&sb.ctx, &home).is_err());
}

#[test]
fn bad_argument_types_give_a_correctable_message() {
    let sb = sandbox();
    let fake = Fake::new(vec![cache(&sb, "npm-cache", 2 * GIB)]);
    let reply = call(&sb, &fake, "apply", json!({ "rule_ids": "npm.cacache", "confirm": true }));
    assert!(is_error(&reply));
    assert!(text_of(&reply).contains("rule_ids must be an array of non-empty strings"));
    let tier = call(&sb, &fake, "apply", json!({ "rule_ids": ["npm.cacache"], "tier": "red" }));
    assert!(text_of(&tier).contains("tier must be one of: green, yellow."));
    let params = rpc(&sb, &fake, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "scan", "arguments": [1] } }));
    assert!(text_of(&params).contains("params must be an object"));
    let unknown = rpc(&sb, &fake, json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "nothing" } }));
    assert_eq!(unknown["error"]["code"], -32602);
}

#[test]
fn list_rules_free_space_and_doctor_answer_with_structured_content() {
    let sb = sandbox();
    let fake = Fake::new(vec![]);
    let listed = call(&sb, &fake, "list_rules", json!({}));
    assert_eq!(listed["result"]["structuredContent"]["count"], 3);
    assert!(text_of(&listed).contains("gradle.version_cache"));
    let only = call(&sb, &fake, "list_rules", json!({ "tier": "yellow" }));
    assert_eq!(only["result"]["structuredContent"]["count"], 0);
    let space = call(&sb, &fake, "free_space", json!({ "path": sb.ctx.home }));
    assert_eq!(space["result"]["structuredContent"]["free"], 100 * GIB);
    let doctor = call(&sb, &fake, "doctor", json!({}));
    assert_eq!(doctor["result"]["structuredContent"]["home"], sb.ctx.home);
    assert_eq!(doctor["result"]["structuredContent"]["rules.loaded"], 3);
    assert_eq!(doctor["result"]["structuredContent"]["safety.confirm_required"], true);
}

#[test]
fn the_server_speaks_only_json_rpc_on_stdout() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let sb = sandbox();
    let scratch = sb.mkdir("scan-root");
    let mut child = Command::new(env!("CARGO_BIN_EXE_dustless"))
        .arg("mcp")
        .env("HOME", &sb.ctx.home)
        .env("XDG_CONFIG_HOME", sb.ctx.xdg_config_home.clone().unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let requests = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "scan", "arguments": { "roots": [scratch] } } }),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for request in &requests {
        writeln!(stdin, "{request}").unwrap();
    }
    writeln!(stdin, "not json").unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let lines: Vec<Value> = String::from_utf8(output.stdout).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(lines.len(), 4);
    assert!(lines.iter().all(|line| line["jsonrpc"] == "2.0"));
    assert!(lines[2]["result"]["content"][0]["text"].as_str().unwrap().contains("Dustless scan"));
    assert_eq!(lines[2]["result"]["structuredContent"]["findings_shown"], 0);
    assert_eq!(lines[3]["error"]["code"], -32700);
}
