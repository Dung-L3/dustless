mod common;
use common::*;
use dustless::pattern::pattern_verdict;
use dustless::rules::{config_dir, defect, load_rules, schema_defect, scope_defect, user_rules_path};
use serde_json::{Map, Value, json};

fn rule(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn base() -> Value {
    json!({ "id": "x.y", "tier": "green", "desc": "d", "paths": { "all": "~/.cache/x" }, "recoveryLabel": "download" })
}

fn with(key: &str, value: Value) -> Map<String, Value> {
    let mut map = rule(base());
    map.insert(key.to_string(), value);
    map
}

#[test]
fn loads_bundled_defaults_when_no_user_file_exists() {
    let sb = sandbox();
    let rules = load_rules(&sb.ctx, None).unwrap();
    assert!(rules.len() >= 20);
    assert!(rules.iter().any(|r| r.id == "gradle.version_cache"));
}

#[test]
fn every_shipped_rule_carries_a_recovery_label() {
    let sb = sandbox();
    assert!(load_rules(&sb.ctx, None).unwrap().iter().all(|r| r.recovery_label.is_some()));
}

#[test]
fn user_file_overrides_a_bundled_rule_by_id() {
    let sb = sandbox();
    sb.rules("- id: npm.npx\n  tier: yellow\n  desc: mine\n  paths: { all: \"~/.npm/_npx\" }\n");
    let rules = load_rules(&sb.ctx, None).unwrap();
    let mine: Vec<_> = rules.iter().filter(|r| r.id == "npm.npx").collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].desc, "mine");
}

#[test]
fn a_rule_keeps_its_id_when_a_platform_lists_several_paths() {
    let sb = sandbox();
    sb.rules("- id: multi\n  tier: green\n  desc: m\n  paths: { mac: [\"~/a\", \"~/b\"], linux: \"~/c\" }\n");
    let rules = load_rules(&sb.ctx, None).unwrap();
    assert_eq!(rules.iter().filter(|r| r.id == "multi").count(), 1);
}

#[test]
fn rejects_an_unknown_tier_and_names_the_offending_id() {
    let sb = sandbox();
    sb.rules("- id: bad.tier\n  tier: purple\n  desc: d\n  paths: { all: \"~/x\" }\n");
    let err = load_rules(&sb.ctx, None).unwrap_err();
    assert!(err.contains("bad.tier"), "{err}");
    assert!(err.contains("tier phải là green|yellow"), "{err}");
}

#[test]
fn rejects_missing_fields_and_names_the_offending_id() {
    let sb = sandbox();
    sb.rules("- id: no.desc\n  tier: green\n  paths: { all: \"~/x\" }\n");
    assert!(load_rules(&sb.ctx, None).unwrap_err().contains("no.desc: thiếu desc"));
    sb.rules("- id: no.paths\n  tier: green\n  desc: d\n");
    assert!(load_rules(&sb.ctx, None).unwrap_err().contains("no.paths: thiếu paths"));
    sb.rules("- tier: green\n  desc: d\n  paths: { all: \"~/x\" }\n");
    assert!(load_rules(&sb.ctx, None).unwrap_err().contains("<thiếu id>: thiếu id"));
}

#[test]
fn rejects_unknown_platform_keys_and_empty_path_lists() {
    let sb = sandbox();
    sb.rules("- id: a\n  tier: green\n  desc: d\n  paths: { beos: \"~/x\" }\n");
    assert!(load_rules(&sb.ctx, None).unwrap_err().contains("paths.beos không phải mac|win|linux|all"));
    sb.rules("- id: a\n  tier: green\n  desc: d\n  paths: { all: [] }\n");
    assert!(load_rules(&sb.ctx, None).unwrap_err().contains("paths.all phải là string hoặc list string không rỗng"));
}

#[test]
fn rejects_a_missing_explicit_file() {
    let sb = sandbox();
    let err = load_rules(&sb.ctx, Some(&sb.path("nope.yaml"))).unwrap_err();
    assert!(err.contains("không tìm thấy file rules"));
}

#[test]
fn user_rules_path_honours_an_absolute_xdg_config_home_only() {
    let mut sb = sandbox();
    assert_eq!(user_rules_path(&sb.ctx), format!("{}/config/dustless/rules.yaml", sb.root.display()));
    sb.ctx.xdg_config_home = Some("relative/dir".to_string());
    assert_eq!(config_dir(&sb.ctx), format!("{}/.config/dustless", sb.ctx.home));
    sb.ctx.xdg_config_home = Some(String::new());
    assert_eq!(config_dir(&sb.ctx), format!("{}/.config/dustless", sb.ctx.home));
}

#[test]
fn the_shipped_rule_set_rejects_a_rule_without_a_recovery_label() {
    let mut map = rule(base());
    map.remove("recoveryLabel");
    assert_eq!(schema_defect(&map, true).as_deref(), Some("thiếu recoveryLabel (download|rebuild)"));
    assert_eq!(schema_defect(&map, false), None);
}

#[test]
fn recovery_label_must_be_download_or_rebuild() {
    assert!(schema_defect(&with("recoveryLabel", json!("maybe")), false).unwrap().contains("recoveryLabel phải là download|rebuild"));
    assert_eq!(schema_defect(&with("recoveryLabel", json!("rebuild")), false), None);
    assert_eq!(schema_defect(&with("recoveryLabel", json!("download")), true), None);
}

#[test]
fn busy_processes_is_validated_and_carried_through() {
    let sb = sandbox();
    sb.rules("- id: b\n  tier: green\n  desc: d\n  busyProcesses: [Foo, bar]\n  paths: { all: \"~/x\" }\n");
    let rules = load_rules(&sb.ctx, None).unwrap();
    let carried = rules.iter().find(|r| r.id == "b").unwrap();
    assert_eq!(carried.busy_processes.as_deref(), Some(&["Foo".to_string(), "bar".to_string()][..]));
    for bad in [json!([]), json!(["ok", ""]), json!(["/", "\\"]), json!("npm")] {
        assert_eq!(schema_defect(&with("busyProcesses", bad), false).as_deref(), Some("busyProcesses phải là list string nêu tên tiến trình"));
    }
}

#[test]
fn stale_days_accepts_positive_integers_only() {
    assert_eq!(schema_defect(&with("staleDays", json!(14)), false), None);
    for bad in [json!(0), json!(-3), json!(1.5), json!("14")] {
        assert!(schema_defect(&with("staleDays", bad), false).unwrap().contains("staleDays phải là số nguyên >= 1"));
    }
}

#[test]
fn git_clean_accepts_a_boolean_and_rejects_a_string() {
    assert_eq!(schema_defect(&with("gitClean", json!(true)), false), None);
    assert!(schema_defect(&with("gitClean", json!("true")), false).unwrap().contains("gitClean phải là boolean"));
}

#[test]
fn native_command_rejects_paths_and_shell_metacharacters() {
    assert_eq!(schema_defect(&with("nativeCommand", json!("npm cache verify")), false), None);
    assert_eq!(schema_defect(&with("nativeCommand", json!("/usr/bin/npm cache")), false).as_deref(), Some("nativeCommand không được là đường dẫn"));
    for bad in ["npm; rm -rf /", "a | b", "a & b", "a `b`", "a $b", "a > b", "a < b"] {
        assert_eq!(schema_defect(&with("nativeCommand", json!(bad)), false).as_deref(), Some("nativeCommand chứa ký tự cấm của shell"), "{bad}");
    }
}

#[test]
fn an_unknown_field_is_rejected() {
    assert_eq!(schema_defect(&with("surprise", json!(1)), false).as_deref(), Some("trường không hợp lệ: surprise"));
}

#[test]
fn match_must_be_a_string_that_compiles() {
    assert_eq!(schema_defect(&with("match", json!("^v[0-9]+$")), false), None);
    assert!(schema_defect(&with("match", json!(5)), false).unwrap().contains("match phải là string"));
    assert!(schema_defect(&with("match", json!("([")), false).unwrap().contains("match không phải regex hợp lệ"));
}

#[test]
fn require_verify_must_be_a_known_verifier() {
    for name in ["gradle_version_unused", "git_clean", "not_in_gitignore"] {
        assert_eq!(schema_defect(&with("requireVerify", json!(name)), false), None);
    }
    assert!(schema_defect(&with("requireVerify", json!("magic")), false).unwrap().contains("requireVerify phải là"));
}

#[test]
fn min_age_days_must_be_a_non_negative_integer() {
    assert_eq!(schema_defect(&with("minAgeDays", json!(0)), false), None);
    assert_eq!(schema_defect(&with("minAgeDays", json!(30)), false), None);
    for bad in [json!(-1), json!(1.5), json!("30")] {
        assert!(schema_defect(&with("minAgeDays", bad), false).unwrap().contains("minAgeDays phải là số nguyên >= 0"));
    }
}

#[test]
fn rule_ids_cannot_carry_yaml_or_path_syntax() {
    for good in ["a", "a.b-c_d", "9lives"] {
        assert_eq!(schema_defect(&with("id", json!(good)), false), None, "{good}");
    }
    for bad in ["", "-a", ".a", "a b", "a/b", "a: b", "a\nb"] {
        assert!(schema_defect(&with("id", json!(bad)), false).is_some(), "{bad:?}");
    }
}

#[test]
fn a_tier_outside_green_and_yellow_cannot_load() {
    for tier in [json!("red"), json!("blocked"), json!(["yellow"]), json!(null), json!(1)] {
        assert!(schema_defect(&with("tier", tier), false).unwrap().starts_with("tier phải là green|yellow"));
    }
}

#[test]
fn windows_browser_rules_target_cache_leaves_never_the_profile_root() {
    let sb = sandbox();
    for rule in load_rules(&sb.ctx, None).unwrap() {
        if rule.id != "browser.chrome" && rule.id != "browser.edge" {
            continue;
        }
        let win = rule.paths.get("win").unwrap().entries();
        assert!(win.len() > 1);
        assert!(win.iter().all(|p| !p.ends_with("User Data") && !p.ends_with("User Data/*")));
    }
}

#[test]
fn shipped_windows_paths_only_reference_known_environment_variables() {
    let sb = sandbox();
    let allowed = ["LOCALAPPDATA", "USERPROFILE"];
    for rule in load_rules(&sb.ctx, None).unwrap() {
        for entry in rule.paths.get("win").map(|p| p.entries()).unwrap_or_default() {
            for part in entry.split('%').skip(1).step_by(2) {
                assert!(allowed.contains(&part), "{} uses %{part}%", rule.id);
            }
        }
    }
}

#[test]
fn scope_is_checked_when_a_rule_is_validated() {
    let sb = sandbox();
    for bad in ["~", "~/*", "/", "~/..", "~/../*"] {
        let mut map = rule(base());
        map.insert("paths".to_string(), json!({ "all": bad }));
        let problem = defect(&sb.ctx, &map, false);
        assert!(problem.is_some(), "{bad}");
        assert!(problem.unwrap().starts_with("paths.all: phạm vi rule"), "{bad}");
    }
    let mut ok = rule(base());
    ok.insert("paths".to_string(), json!({ "all": "~/.cache/x" }));
    assert_eq!(defect(&sb.ctx, &ok, false), None);
}

#[test]
fn a_hand_written_over_broad_rule_loads_but_scope_defect_names_it() {
    let sb = sandbox();
    sb.rules_for("evil", "green", "~/*");
    let rules = load_rules(&sb.ctx, None).unwrap();
    let evil = rules.iter().find(|r| r.id == "evil").unwrap();
    let paths = serde_json::to_value(&evil.paths).unwrap();
    assert_eq!(scope_defect(&sb.ctx, Some(&paths)).unwrap(), "paths.all: phạm vi rule chọn thư mục con trực tiếp của $HOME");
    assert!(pattern_verdict(&sb.ctx, "~/*").is_err());
}

#[test]
fn the_cli_lists_rules_as_json() {
    let sb = sandbox();
    let out = sb.cli(&["rule", "list", "--json"]);
    assert!(out.status.success());
    let list = json(&out);
    assert!(list.as_array().unwrap().iter().any(|r| r["id"] == "bun.cache" && r["tier"] == "green"));
}

#[test]
fn the_cli_validate_refuses_a_broad_hand_written_rule() {
    let sb = sandbox();
    sb.rules_for("evil", "green", "~/*");
    let out = sb.cli(&["rule", "validate", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(json(&out)["error"].as_str().unwrap().contains("evil: paths.all"));
}

#[test]
fn app_logs_keeps_crash_reports_without_lookahead() {
    let sb = sandbox();
    let rules = load_rules(&sb.ctx, None).unwrap();
    let logs = rules.iter().find(|r| r.id == "macos.app_logs").unwrap();
    let pattern = logs.match_name.as_deref();
    let names = [
        "DiagnosticReports", "CrashReporter", "Homebrew", "D", "Diag", "DiagnosticReport", "DiagnosticReportsX",
        "DiagnosticReports.old", "CrashReporter2", "Crash", "crashreporter", "diagnosticreports", "Xcode",
    ];
    for name in names {
        let kept = name == "DiagnosticReports" || name == "CrashReporter";
        let path = format!("/h/Library/Logs/{name}");
        assert_eq!(dustless::pattern::matches_basename(&path, pattern), !kept, "{name}");
    }
}
