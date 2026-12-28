mod common;
use common::*;

fn fake_ps(sb: &Sandbox, listing: &str, exit: i32) -> String {
    let bin = sb.mkdir("fakebin");
    let script = format!("#!/bin/sh\nprintf '%s\\n' {}\nexit {exit}\n", shell_words(listing));
    let ps = format!("{bin}/ps");
    std::fs::write(&ps, script).unwrap();
    std::fs::write(format!("{bin}/tasklist"), "#!/bin/sh\nexit 1\n").unwrap();
    for name in ["ps", "tasklist"] {
        std::process::Command::new("chmod").args(["+x", &format!("{bin}/{name}")]).status().unwrap();
    }
    format!("{bin}:/usr/bin:/bin")
}

fn shell_words(listing: &str) -> String {
    listing.lines().map(|line| format!("'{}'", line.replace('\'', ""))).collect::<Vec<_>>().join(" ")
}

fn busy_run(sb: &Sandbox, path_env: &str) -> serde_json::Value {
    sb.mkdir_home(".npm/_cacache");
    sb.write_home(".npm/_cacache/f", 50);
    let out = sb.cli_with(&["apply", "--json", "--yes"], &[("PATH", path_env)]);
    json(&out)
}

fn cacache(report: &serde_json::Value) -> &serde_json::Value {
    report["outcomes"].as_array().unwrap().iter().find(|o| o["ruleId"] == "npm.cacache").unwrap()
}

#[test]
fn a_running_npm_command_blocks_the_npm_cache_and_a_bare_node_does_not() {
    let sb = sandbox();
    let busy = busy_run(&sb, &fake_ps(&sb, "npm run build\n/usr/bin/zsh", 0));
    assert_eq!(cacache(&busy)["status"], "skipped");
    assert_eq!(cacache(&busy)["detail"]["code"], "busy_process");
    assert_eq!(cacache(&busy)["detail"]["params"]["names"], "npm");
    assert!(exists(&sb.home_path(".npm/_cacache/f")));
    let sb = sandbox();
    let idle = busy_run(&sb, &fake_ps(&sb, "node /usr/local/lib/server.js\n/usr/bin/zsh", 0));
    assert_eq!(cacache(&idle)["status"], "deleted");
}

#[test]
fn an_ambient_npm_exec_server_does_not_block_the_npm_cache() {
    let sb = sandbox();
    let report = busy_run(&sb, &fake_ps(&sb, "npm exec some-mcp-server\n/usr/bin/zsh", 0));
    assert_eq!(cacache(&report)["status"], "deleted");
}

#[test]
fn no_process_listing_at_all_keeps_the_fail_closed_skip() {
    let sb = sandbox();
    let report = busy_run(&sb, &fake_ps(&sb, "", 1));
    assert_eq!(cacache(&report)["status"], "skipped");
    assert_eq!(cacache(&report)["detail"]["code"], "listing_unavailable");
    assert!(exists(&sb.home_path(".npm/_cacache/f")));
}

#[test]
fn a_rule_that_declares_no_busy_process_never_lists_the_process_table() {
    let sb = sandbox();
    sb.write_home(".cache/uv/f", 10);
    sb.rules_for("plain.rule", "green", "~/.cache/plain");
    sb.write_home(".cache/plain/f", 10);
    let path_env = fake_ps(&sb, "", 1);
    let out = sb.cli_with(&["apply", "--json", "--yes"], &[("PATH", &path_env)]);
    let report = json(&out);
    let plain = report["outcomes"].as_array().unwrap().iter().find(|o| o["ruleId"] == "plain.rule").unwrap();
    assert_eq!(plain["status"], "deleted");
}

#[test]
fn the_cli_apply_without_yes_deletes_nothing_and_reports_an_idle_report() {
    let sb = sandbox();
    sb.write_home(".cache/uv/f", 10);
    let out = sb.cli(&["apply", "--json"]);
    assert!(out.status.success());
    let report = json(&out);
    assert_eq!(report["outcomes"].as_array().unwrap().len(), 0);
    assert_eq!(report["deletedBytes"], 0);
    assert!(exists(&sb.home_path(".cache/uv/f")));
}

#[test]
fn the_cli_only_file_limits_the_delete_to_the_listed_paths() {
    let sb = sandbox();
    sb.write_home(".cache/uv/f", 10);
    sb.write_home(".cache/pip/f", 10);
    let selection = sb.path("selection.json");
    std::fs::write(&selection, serde_json::to_string(&[sb.home_path(".cache/uv")]).unwrap()).unwrap();
    let out = sb.cli(&["apply", "--json", "--yes", "--only-file", &selection]);
    let report = json(&out);
    let status = |rule: &str| report["outcomes"].as_array().unwrap().iter().find(|o| o["ruleId"] == rule).unwrap()["status"].clone();
    assert_eq!(status("uv.cache"), "deleted");
    assert_eq!(status("pip.cache"), "skipped");
    assert!(exists(&sb.home_path(".cache/pip/f")));
    assert!(!exists(&sb.home_path(".cache/uv")));
}

#[test]
fn the_cli_only_file_rejects_a_non_array_selection() {
    let sb = sandbox();
    let selection = sb.path("selection.json");
    std::fs::write(&selection, "{\"a\":1}").unwrap();
    let out = sb.cli(&["apply", "--json", "--yes", "--only-file", &selection]);
    assert_eq!(out.status.code(), Some(1));
    assert!(json(&out)["error"].as_str().unwrap().contains("phải là một mảng JSON"));
}

#[test]
fn the_cli_rejects_unknown_flags_and_commands_with_the_json_error_shape() {
    let sb = sandbox();
    let flag = sb.cli(&["scan", "--bogus", "--json"]);
    assert_eq!(flag.status.code(), Some(1));
    assert!(json(&flag)["error"].as_str().unwrap().starts_with("unknown flag --bogus for scan"));
    let command = sb.cli(&["frobnicate", "--json"]);
    assert_eq!(command.status.code(), Some(1));
    assert!(json(&command)["error"].as_str().unwrap().contains("lệnh không hợp lệ"));
    let deferred = sb.cli(&["apps", "--json"]);
    assert_eq!(deferred.status.code(), Some(1));
    assert!(json(&deferred)["error"].as_str().unwrap().contains("chưa có trong engine Rust"));
}

#[test]
fn the_cli_version_matches_package_json() {
    let sb = sandbox();
    let manifest: serde_json::Value = serde_json::from_str(include_str!("../../package.json")).unwrap();
    let out = sb.cli(&["version", "--json"]);
    assert_eq!(json(&out)["version"], manifest["version"]);
    let plain = sb.cli(&["version"]);
    assert_eq!(String::from_utf8_lossy(&plain.stdout).trim(), manifest["version"].as_str().unwrap());
}
