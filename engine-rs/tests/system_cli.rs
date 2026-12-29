mod common;
use common::*;
use std::fs;

fn stderr(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn stdout(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn rules_file(sb: &Sandbox) -> String {
    sb.path("config/dustless/rules.yaml")
}

fn ids(sb: &Sandbox) -> Vec<String> {
    let listed = json(&sb.cli(&["rule", "list", "--json"]));
    listed.as_array().unwrap().iter().map(|rule| rule["id"].as_str().unwrap().to_string()).collect()
}

#[test]
fn rule_add_appends_a_rule_the_merged_database_then_accepts() {
    let sb = sandbox();
    let target = sb.home_path(".mycache");
    let run = sb.cli(&["rule", "add", "my.rule", "green", "desc của tôi", "download", &target]);
    assert_eq!(run.status.code(), Some(0));
    assert!(stdout(&run).contains("my.rule"));
    let listed = json(&sb.cli(&["rule", "list", "--json"]));
    let found = listed.as_array().unwrap().iter().find(|rule| rule["id"] == "my.rule").unwrap();
    assert_eq!(found["tier"], "green");
    assert_eq!(found["desc"], "desc của tôi");
    let written = fs::read_to_string(rules_file(&sb)).unwrap();
    assert_eq!(
        written,
        format!("\n- id: \"my.rule\"\n  tier: green\n  desc: \"desc của tôi\"\n  recoveryLabel: download\n  paths:\n    all: {}\n", serde_json::to_string(&target).unwrap())
    );
}

#[test]
fn rule_add_with_several_paths_writes_a_list_the_loader_reads_back() {
    let sb = sandbox();
    let run = sb.cli(&["rule", "add", "my.multi", "yellow", "two paths", "rebuild", &sb.home_path(".one"), &sb.home_path(".two")]);
    assert_eq!(run.status.code(), Some(0));
    let listed = json(&sb.cli(&["rule", "list", "--json"]));
    let found = listed.as_array().unwrap().iter().find(|rule| rule["id"] == "my.multi").unwrap();
    assert_eq!(found["paths"]["all"].as_array().unwrap().len(), 2);
    assert_eq!(found["recoveryLabel"], "rebuild");
}

#[test]
fn rule_add_refuses_a_rule_without_a_recovery_label_or_with_bad_fields() {
    let sb = sandbox();
    let missing = sb.cli(&["rule", "add", "my.other", "green", "desc", &sb.home_path(".othercache")]);
    assert_eq!(missing.status.code(), Some(1));
    assert_eq!(stdout(&missing), "");
    assert!(!ids(&sb).contains(&"my.other".to_string()));
    let tier = sb.cli(&["rule", "add", "my.badtier", "purple", "desc", "download", &sb.home_path(".bad")]);
    assert_eq!(tier.status.code(), Some(1));
    assert!(stderr(&tier).contains("green|yellow"));
    let bad_id = sb.cli(&["rule", "add", "my bad id", "green", "desc", "download", &sb.home_path(".bad")]);
    assert_eq!(bad_id.status.code(), Some(1));
    assert!(stderr(&bad_id).contains("id"));
    let injected = sb.cli(&["rule", "add", "my.rule\n- id: evil", "green", "desc", "download", &sb.home_path(".bad")]);
    assert_eq!(injected.status.code(), Some(1));
    assert!(stderr(&injected).contains("id"));
    let recovery = sb.cli(&["rule", "add", "my.x", "green", "desc", "later", &sb.home_path(".bad")]);
    assert!(stderr(&recovery).contains("download hoặc rebuild"));
    assert!(!exists(&rules_file(&sb)));
    let numeric = sb.cli(&["rule", "add", "123", "green", "numeric id", "download", &sb.home_path(".numeric")]);
    assert_eq!(numeric.status.code(), Some(0));
    assert!(ids(&sb).contains(&"123".to_string()));
}

#[test]
fn rule_add_refuses_every_path_that_reaches_home_and_leaves_the_file_untouched() {
    let sb = sandbox();
    sb.rules("- id: test.seed\n  tier: green\n  desc: seed\n  recoveryLabel: download\n  paths: { all: \"/tmp/dustless-seed-none\" }\n");
    let before = fs::read(rules_file(&sb)).unwrap();
    for (index, pattern) in ["~", "~/..", "~/*", sb.ctx.home.as_str()].iter().enumerate() {
        let run = sb.cli(&["rule", "add", &format!("evil.{index}"), "green", "test rule", "download", pattern]);
        assert_eq!(run.status.code(), Some(1), "{pattern}");
        assert!(!stderr(&run).is_empty());
        assert_eq!(stdout(&run), "");
    }
    assert_eq!(fs::read(rules_file(&sb)).unwrap(), before);
    assert!(!ids(&sb).iter().any(|id| id.starts_with("evil.")));
}

#[test]
fn rule_add_without_arguments_prints_its_usage() {
    let sb = sandbox();
    let run = sb.cli(&["rule", "add", "only.id"]);
    assert_eq!(run.status.code(), Some(1));
    assert!(stderr(&run).contains("dùng: dustless rule add"));
}

#[test]
fn doctor_reports_the_sandbox_home_and_the_rule_count() {
    let sb = sandbox();
    let run = sb.cli(&["doctor", "--json"]);
    assert_eq!(run.status.code(), Some(0));
    let report = json(&run);
    assert_eq!(report["home"], sb.ctx.home);
    assert!(report["configDir"].as_str().unwrap().starts_with(&sb.path("")));
    assert_eq!(report["rules"].as_u64().unwrap() as usize, ids(&sb).len());
    assert_eq!(report["paths"]["~/Library/Mail"], "không có");
    let keys: Vec<&str> = report["paths"].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys.len(), 5);
    assert!(report["hygiene"]["items"].is_array());
    let human = sb.cli(&["doctor"]);
    assert_eq!(human.status.code(), Some(0));
    assert!(stdout(&human).contains("~/.npm/_cacache"));
    assert!(stdout(&human).contains("✔ không thấy dấu hiệu thiếu Full Disk Access"));
}

#[test]
fn doctor_flags_a_launch_agent_pointing_at_a_deleted_binary() {
    let sb = sandbox();
    let agents = sb.mkdir_home("Library/LaunchAgents");
    let plist = |program: &str| format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Program</key><string>{program}</string></dict></plist>");
    fs::write(format!("{agents}/com.ghost.test.plist"), plist("/nonexistent/definitely-not-here")).unwrap();
    fs::write(format!("{agents}/com.alive.test.plist"), plist("/bin/ls")).unwrap();
    let report = json(&sb.cli(&["doctor", "--json"]));
    let items = report["hygiene"]["items"].as_array().unwrap();
    let find = |label: &str| items.iter().find(|item| item["label"] == label);
    if cfg!(target_os = "macos") {
        let ghost = find("com.ghost.test").unwrap();
        assert_eq!(ghost["severity"], "warn");
        assert!(ghost["detail"].as_str().unwrap().contains("xoá"));
        assert!(ghost["detail"].as_str().unwrap().contains("/nonexistent/definitely-not-here"));
        let alive = find("com.alive.test").unwrap();
        assert_eq!(alive["severity"], "info");
        assert!(!alive["detail"].as_str().unwrap().contains("xoá"));
    }
}

#[test]
fn argument_errors_are_json_when_asked_and_exit_one() {
    let sb = sandbox();
    let both = sb.cli(&["awdl", "--on", "--off", "--json"]);
    assert_eq!(both.status.code(), Some(1));
    assert_eq!(json(&both)["error"], "chọn một trong hai: --on hoặc --off");
    let mode = sb.cli(&["power", "--low-power-mode", "maybe", "--json"]);
    assert_eq!(mode.status.code(), Some(1));
    assert_eq!(json(&mode)["error"], "--low-power-mode nhận on hoặc off");
    let pid = sb.cli(&["ram", "--kill", "abc", "--json"]);
    assert_eq!(pid.status.code(), Some(1));
    assert_eq!(json(&pid)["error"], "--kill requires a positive PID");
    let flag = sb.cli(&["net", "--bogus", "--json"]);
    assert!(json(&flag)["error"].as_str().unwrap().contains("unknown flag --bogus for net"));
}

#[test]
fn ram_kill_refuses_without_confirm_and_never_signals() {
    let sb = sandbox();
    let init = sb.cli(&["ram", "--kill", "1", "--json"]);
    assert_eq!(init.status.code(), Some(1));
    assert_eq!(json(&init), serde_json::json!({ "ok": false, "reason": "refusing to kill PID 1" }));
    let missing = sb.cli(&["ram", "--kill", "99999999", "--confirm", "--json"]);
    assert_eq!(json(&missing)["reason"], "process not found");
    let human = sb.cli(&["ram", "--kill", "1"]);
    assert_eq!(human.status.code(), Some(1));
    assert!(stderr(&human).contains("✖ Refused: refusing to kill PID 1"));
}

#[test]
fn ram_json_has_the_memory_and_process_shapes_the_app_decodes() {
    let sb = sandbox();
    let report = json(&sb.cli(&["ram", "--json"]));
    for key in ["total", "used", "available", "free", "compressed", "swapTotal", "swapUsed", "pressure", "pressurePercent"] {
        assert!(report["memory"].get(key).is_some(), "{key}");
    }
    let first = &report["processes"][0];
    for key in ["pid", "ppid", "name", "command", "cpu", "mem", "owner", "root", "category"] {
        assert!(first.get(key).is_some(), "{key}");
    }
}

#[test]
fn print_privilege_rules_are_exact_and_pure_reads() {
    let sb = sandbox();
    let awdl = json(&sb.cli_with(&["awdl", "--print-privilege", "--json"], &[("USER", "mac")]));
    assert_eq!(awdl["rule"], "mac ALL=(root) NOPASSWD: /sbin/ifconfig awdl0 down, /sbin/ifconfig awdl0 up\n");
    assert_eq!(awdl["path"], "/etc/sudoers.d/dustless-awdl");
    let power = sb.cli_with(&["power", "--print-privilege"], &[("USER", "mac")]);
    assert_eq!(stdout(&power), "mac ALL=(root) NOPASSWD: /usr/bin/pmset -b lowpowermode 0, /usr/bin/pmset -b lowpowermode 1\n");
    let hostile = sb.cli_with(&["awdl", "--print-privilege", "--json"], &[("USER", "mac ALL=(root) NOPASSWD: /bin/sh")]);
    assert_eq!(hostile.status.code(), Some(1));
    assert!(json(&hostile)["error"].as_str().unwrap().contains("cho quy tắc sudoers"));
    let empty = sb.cli_with(&["power", "--print-privilege", "--json"], &[("USER", "")]);
    assert_eq!(empty.status.code(), Some(1));
}
