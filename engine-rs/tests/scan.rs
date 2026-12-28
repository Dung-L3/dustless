mod common;
use common::*;
use dustless::scan::{ScanOptions, scan, within_roots};
use dustless::space::{MeasuredPath, accounted_bytes, adjust_scan_accounting, is_nested, tree_usage};
use dustless::types::*;
use std::os::unix::fs::symlink;

fn run(sb: &Sandbox) -> ScanReport {
    scan(&sb.ctx, &ScanOptions { roots: Some(vec![sb.ctx.home.clone()]), min_bytes: 0 }).unwrap()
}

fn only<'a>(report: &'a ScanReport, rule: &str) -> Vec<&'a Finding> {
    report.findings.iter().filter(|f| f.rule_id == rule).collect()
}

fn unscannable<'a>(report: &'a ScanReport, rule: &str) -> Option<&'a UnscannableRule> {
    report.unscannable.iter().find(|u| u.rule_id == rule)
}

#[test]
// Fixture sizes are multiples of 4 KiB because findings count allocated blocks (DECISIONS 214).
fn reports_byte_totals_newest_mtime_and_a_fresh_downgrade() {
    let sb = sandbox();
    sb.write_home(".npm/_npx/a/p.js", 12_288);
    sb.write_home(".npm/_npx/b.js", 4_096);
    stamp(&sb.home_path(".npm/_npx"), 10.0);
    sb.write_home(".gradle/wrapper/dists/x.zip", 4_096);
    stamp(&sb.home_path(".gradle/wrapper/dists"), 20.0);
    let report = run(&sb);
    let npx = only(&report, "npm.npx");
    assert_eq!(npx.len(), 1);
    assert_eq!((npx[0].bytes, npx[0].tier, npx[0].note.len()), (16_384, Tier::Green, 0));
    let wrapper = only(&report, "gradle.wrapper");
    assert_eq!(wrapper[0].tier, Tier::Yellow);
    assert_eq!(wrapper[0].note[0].code, "min_age");
    assert_eq!(wrapper[0].note[0].params.as_ref().unwrap()["min"], "90");
    assert_eq!(report.totals.green.count, 1);
    assert_eq!(report.totals.yellow.count, 1);
    assert_eq!(report.reclaimable, 20_480);
    assert_eq!(report.platform, dustless::util::PLATFORM);
    assert_eq!(report.schema_version, 2);
}

#[test]
fn age_days_comes_from_the_newest_mtime_in_the_tree() {
    let sb = sandbox();
    sb.write_home(".npm/_npx/old", 100);
    sb.write_home(".npm/_npx/new", 100);
    stamp(&sb.home_path(".npm/_npx"), 50.0);
    stamp(&sb.home_path(".npm/_npx/new"), 2.0);
    let report = run(&sb);
    let age = only(&report, "npm.npx")[0].age_days;
    assert!((1.9..2.1).contains(&age), "{age}");
}

#[test]
fn never_emits_a_red_path_and_reports_the_rule_as_unscannable() {
    let sb = sandbox();
    sb.write_home("Library/Mail/x", 100);
    sb.write_home("Documents/proj/x", 100);
    sb.rules(
        "- id: red.mail\n  tier: green\n  desc: m\n  paths: { all: \"~/Library/Mail\" }\n- id: red.docs\n  tier: green\n  desc: d\n  paths: { all: \"~/Documents/proj\" }\n",
    );
    let report = run(&sb);
    assert!(report.findings.iter().all(|f| !f.path.contains("Mail") && !f.path.contains("Documents")));
    assert_eq!(unscannable(&report, "red.mail").unwrap().reason, "red");
    assert_eq!(unscannable(&report, "red.docs").unwrap().reason, "red");
    assert!(report.unscannable_summary.red >= 2);
}

#[test]
fn a_path_that_resolves_into_a_red_directory_is_not_counted() {
    let sb = sandbox();
    sb.write_home("Documents/secret/x", 100);
    std::fs::create_dir_all(sb.home_path(".cache")).unwrap();
    symlink(sb.home_path("Documents/secret"), sb.home_path(".cache/uv")).unwrap();
    let report = run(&sb);
    assert!(only(&report, "uv.cache").is_empty());
    assert_eq!(unscannable(&report, "uv.cache").unwrap().reason, "red");
}

#[test]
fn min_bytes_filters_small_findings() {
    let sb = sandbox();
    sb.write_home(".npm/_npx/a", 100);
    sb.write_home(".cache/uv/a", 20_480);
    let all = run(&sb);
    assert_eq!(all.findings.len(), 2);
    let big = scan(&sb.ctx, &ScanOptions { roots: Some(vec![sb.ctx.home.clone()]), min_bytes: 8_192 }).unwrap();
    assert_eq!(big.findings.len(), 1);
    assert_eq!(big.findings[0].rule_id, "uv.cache");
}

#[test]
fn findings_are_ordered_by_size_descending() {
    let sb = sandbox();
    sb.write_home(".npm/_npx/a", 4_096);
    sb.write_home(".cache/uv/a", 20_480);
    sb.write_home(".cache/pip/a", 8_192);
    let sizes: Vec<u64> = run(&sb).findings.iter().map(|f| f.bytes).collect();
    assert_eq!(sizes, vec![20_480, 8_192, 4_096]);
}

#[test]
fn roots_match_on_a_path_boundary_not_a_string_prefix() {
    let roots = vec!["/home/u/cache".to_string()];
    assert!(within_roots("/home/u/cache", &roots));
    assert!(within_roots("/home/u/cache/x", &roots));
    assert!(!within_roots("/home/u/cache-evil", &roots));
    assert!(!within_roots("/home/u/cach", &roots));
    assert!(within_roots("/anything", &["/".to_string()]));
}

#[test]
fn a_rule_with_no_path_for_this_platform_is_not_supported() {
    let sb = sandbox();
    let other = if cfg!(windows) { "mac" } else { "win" };
    sb.rules(&format!("- id: elsewhere\n  tier: green\n  desc: e\n  paths: {{ {other}: \"~/x\" }}\n"));
    let report = run(&sb);
    let entry = unscannable(&report, "elsewhere").unwrap();
    assert_eq!(entry.reason, "not_supported");
    assert!(entry.path_patterns.is_empty());
}

#[test]
fn an_absent_path_yields_the_reason_absent() {
    let sb = sandbox();
    sb.rules_for("gone", "green", "~/.never/created");
    let entry = unscannable(&run(&sb), "gone").unwrap().clone();
    assert_eq!(entry.reason, "absent");
    assert_eq!(entry.path_patterns, vec!["~/.never/created".to_string()]);
}

#[test]
fn rules_that_reach_home_the_root_or_the_children_of_home_are_protected() {
    let sb = sandbox();
    sb.write_home("keep/x", 100);
    sb.rules(
        "- id: p.home\n  tier: green\n  desc: h\n  paths: { all: \"~\" }\n- id: p.root\n  tier: green\n  desc: r\n  paths: { all: \"/\" }\n- id: p.parent\n  tier: green\n  desc: p\n  paths: { all: \"~/..\" }\n- id: p.children\n  tier: green\n  desc: c\n  paths: { all: \"~/*\" }\n",
    );
    let report = run(&sb);
    for id in ["p.home", "p.root", "p.parent", "p.children"] {
        assert_eq!(unscannable(&report, id).unwrap().reason, "protected", "{id}");
    }
    assert!(report.findings.iter().all(|f| !f.rule_id.starts_with("p.")));
    assert_eq!(report.reclaimable, 0);
    assert_eq!(report.unscannable_summary.protected, 4);
}

#[test]
fn an_unsupported_pattern_is_reported_as_not_supported() {
    let sb = sandbox();
    sb.rules_for("deep", "green", "~/a/**/b");
    assert_eq!(unscannable(&run(&sb), "deep").unwrap().reason, "not_supported");
}

#[test]
fn a_rule_with_a_scannable_path_and_no_findings_is_not_unscannable() {
    let sb = sandbox();
    sb.mkdir_home(".cache/uv/empty");
    let report = run(&sb);
    assert!(only(&report, "uv.cache").is_empty());
    assert!(unscannable(&report, "uv.cache").is_none());
}

#[test]
fn the_summary_always_carries_every_reason_key() {
    let sb = sandbox();
    let report = run(&sb);
    let value = serde_json::to_value(&report).unwrap();
    for key in ["absent", "no_access", "not_supported", "error", "red", "protected"] {
        assert!(value["unscannableSummary"][key].is_number(), "{key}");
    }
}

#[test]
fn a_hardlinked_file_is_counted_once_per_tree() {
    let sb = sandbox();
    let first = sb.write_home(".npm/_cacache/content/one", 8_192);
    std::fs::hard_link(&first, sb.home_path(".npm/_cacache/content/two")).unwrap();
    sb.write_home(".npm/_cacache/index/e", 4_096);
    let usage = tree_usage(&sb.home_path(".npm/_cacache")).unwrap();
    assert_eq!(usage.bytes, 12_288);
    assert_eq!(only(&run(&sb), "npm.cacache")[0].bytes, 12_288);
}

#[test]
fn a_symlinked_root_is_measured_as_the_link_not_its_target() {
    let sb = sandbox();
    sb.write("real/big", 50_000);
    std::fs::create_dir_all(sb.home_path(".cache")).unwrap();
    symlink(sb.path("real"), sb.home_path(".cache/pip")).unwrap();
    let report = run(&sb);
    let pip = only(&report, "pip.cache");
    assert_eq!(pip.len(), 1);
    assert!(pip[0].bytes < 1_000, "{}", pip[0].bytes);
}

#[test]
fn a_blocked_finding_is_bucketed_apart_and_excluded_from_reclaimable() {
    let sb = sandbox();
    sb.write_home("work/app/node_modules/dep/index.js", 2_000);
    sb.write_home("work/app/node_modules/.package-lock.json", 5);
    stamp(&sb.home_path("work/app/node_modules"), 60.0);
    sb.write_home("work/app/package.json", 10);
    let report = run(&sb);
    let modules = only(&report, "project.node_modules");
    assert_eq!(modules.len(), 1);
    assert!(modules[0].blocked);
    assert!(!modules[0].verified);
    assert_eq!(modules[0].note[0].params.as_ref().unwrap()["cause"], "node_stale");
    assert_eq!(report.totals.blocked.count, 1);
    assert_eq!(report.totals.yellow.count, 0);
    assert_eq!(report.reclaimable, 0);
}

#[test]
fn the_json_shape_uses_the_camel_case_field_names_the_app_decodes() {
    let sb = sandbox();
    sb.write_home(".npm/_npx/a", 100);
    let out = sb.cli(&["scan", "--json"]);
    let value = json(&out);
    for key in ["schemaVersion", "findings", "totals", "reclaimable", "freeBefore", "platform", "scannedMs", "unscannable", "unscannableSummary"] {
        assert!(value.get(key).is_some(), "{key}");
    }
    let found = value["findings"].as_array().unwrap().iter().find(|f| f["ruleId"] == "npm.npx").unwrap();
    for key in ["ruleId", "tier", "desc", "path", "bytes", "mtime", "atime", "ageDays", "verified", "blocked", "note"] {
        assert!(found.get(key).is_some(), "{key}");
    }
    assert!(value["scannedMs"].is_u64());
}

fn parent_and_child(sb: &Sandbox) -> ScanReport {
    sb.write_home("nest/outer/inner/f", 8_192);
    sb.write_home("nest/outer/g", 4_096);
    sb.rules(
        "- id: n.parent\n  tier: green\n  desc: p\n  paths: { all: \"~/nest/outer\" }\n- id: n.child\n  tier: green\n  desc: c\n  paths: { all: \"~/nest/outer/inner\" }\n",
    );
    adjust_scan_accounting(run(sb))
}

#[test]
fn a_parent_and_a_child_directory_are_not_counted_twice() {
    let sb = sandbox();
    let report = parent_and_child(&sb);
    assert_eq!(report.findings.len(), 2);
    assert_eq!(report.reclaimable, 12_288);
    assert_eq!(report.totals.green.count, 2);
}

#[test]
fn the_accounting_helper_drops_a_nested_path_and_keeps_the_parent() {
    let entries = vec![
        MeasuredPath { path: "/a/b/c".into(), bytes: 5 },
        MeasuredPath { path: "/a/b".into(), bytes: 10 },
        MeasuredPath { path: "/a/bc".into(), bytes: 7 },
    ];
    assert_eq!(accounted_bytes(&entries), 17);
    assert!(is_nested("/a/b/c", "/a/b"));
    assert!(is_nested("/a/b/", "/a/b"));
    assert!(!is_nested("/a/bc", "/a/b"));
}

#[test]
fn a_glob_that_matches_nothing_in_an_existing_folder_is_absent_not_an_error() {
    let sb = sandbox();
    sb.write_home(".android/avd/.keep", 0);
    sb.rules("- id: t.emptyglob\n  tier: green\n  desc: e\n  paths: { all: \"~/.android/avd/*.avd\" }\n");
    let report = run(&sb);
    let entry = unscannable(&report, "t.emptyglob").unwrap();
    assert_eq!(entry.reason, "absent");
    assert_eq!(entry.path_patterns, ["~/.android/avd/*.avd"]);
}

#[test]
fn a_failing_pattern_outranks_an_empty_one() {
    use std::os::unix::fs::PermissionsExt;
    let sb = sandbox();
    sb.write_home("rank-empty/.keep", 0);
    sb.write_home("rank-locked/inner/f", 1);
    let locked = sb.home_path("rank-locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    sb.rules("- id: t.rank\n  tier: green\n  desc: r\n  paths: { all: [\"~/rank-empty/*\", \"~/rank-locked/*\"] }\n");
    let report = run(&sb);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(unscannable(&report, "t.rank").unwrap().reason, "no_access");
}

#[test]
fn symlinks_to_files_and_dangling_symlinks_do_not_fail_a_glob() {
    let sb = sandbox();
    sb.write_home("glob/proj/out/o.bin", 4_096);
    sb.write_home("glob/note.md", 1);
    symlink(sb.home_path("glob/note.md"), sb.home_path("glob/file-link")).unwrap();
    symlink(sb.home_path("glob/nowhere"), sb.home_path("glob/dangling")).unwrap();
    sb.rules("- id: t.links\n  tier: green\n  desc: l\n  paths: { all: \"~/glob/*/out\" }\n");
    let report = run(&sb);
    let paths: Vec<&str> = only(&report, "t.links").iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, [sb.home_path("glob/proj/out")]);
    assert!(unscannable(&report, "t.links").is_none());
}

#[test]
fn a_star_never_matches_a_hidden_folder_and_a_build_folder_needs_a_build_file_beside_it() {
    let sb = sandbox();
    for dir in ["app/build", ".tool/app/build", "src/build", "gradle/build"] {
        sb.write_home(&format!("p/{dir}/out.bin"), 4_096);
    }
    sb.write_home("p/app/package.json", 2);
    sb.write_home("p/.tool/app/package.json", 2);
    sb.write_home("p/gradle/build.gradle.kts", 0);
    sb.write_home("p/src/BUILD.gn", 0);
    sb.rules("- id: t.build\n  tier: yellow\n  desc: b\n  paths: { all: [\"~/p/*/build\", \"~/p/*/*/build\"] }\n");
    let report = run(&sb);
    // the bundled project.build rule claims these folders before t.build does, so match on the path
    let root = sb.home_path("p/");
    let mut paths: Vec<String> = report.findings.iter().filter(|f| f.path.starts_with(&root)).map(|f| f.path.clone()).collect();
    paths.sort();
    assert_eq!(paths, [sb.home_path("p/app/build"), sb.home_path("p/gradle/build")]);
}
