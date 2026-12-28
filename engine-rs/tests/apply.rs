mod common;
use common::*;
use dustless::apply::{Options, apply};
use dustless::types::*;
use std::collections::HashSet;
use std::os::unix::fs::symlink;

fn setup(sb: &Sandbox) {
    sb.rules_for("test.cache", "green", &sb.path("box-*"));
}

fn go(sb: &Sandbox, findings: Vec<Finding>, opts: Options) -> ApplyReport {
    apply(&sb.ctx, &report(findings), &opts).unwrap()
}

fn yes(rule: &str) -> Options<'static> {
    Options { tiers: choices(rule, "green"), assume_yes: true, ..Options::default() }
}

fn code(outcome: &ApplyOutcome) -> &str {
    outcome.detail.as_ref().map(|d| d.code.as_str()).unwrap_or("")
}

fn dir_with_file(sb: &Sandbox, rel: &str, size: usize) -> String {
    sb.write(&format!("{rel}/f"), size);
    sb.path(rel)
}

#[test]
fn control_a_clean_directory_is_deleted() {
    let sb = sandbox();
    setup(&sb);
    let dir = dir_with_file(&sb, "box-a", 7);
    let result = go(&sb, vec![finding("test.cache", &dir, Tier::Green, 7)], yes("test.cache"));
    assert_eq!(result.outcomes[0].status, ApplyStatus::Deleted);
    assert_eq!(result.deleted_bytes, 7);
    assert!(!exists(&dir));
}

#[test]
fn a_red_path_is_refused_before_anything_else() {
    let sb = sandbox();
    setup(&sb);
    let red = sb.write("box-red/Documents/keep.txt", 4);
    let docs = sb.path("box-red/Documents");
    let result = go(&sb, vec![finding("test.cache", &docs, Tier::Green, 4)], yes("test.cache"));
    assert_eq!((result.outcomes[0].status, code(&result.outcomes[0])), (ApplyStatus::Failed, "red_list"));
    assert!(exists(&red));
}

#[test]
fn leaf_symlinks_to_home_its_parent_and_the_root_are_refused_and_nothing_is_followed() {
    let sb = sandbox();
    setup(&sb);
    sb.mkdir("box-links");
    let canary = sb.write_home("canary.txt", 4);
    symlink(&sb.ctx.home, sb.path("box-links/home")).unwrap();
    symlink(std::env::temp_dir(), sb.path("box-links/parent")).unwrap();
    symlink("/", sb.path("box-links/root")).unwrap();
    let links = ["home", "parent", "root"].map(|name| sb.path(&format!("box-links/{name}")));
    let findings = links.iter().map(|link| finding("test.cache", link, Tier::Green, 4)).collect();
    let result = go(&sb, findings, yes("test.cache"));
    for outcome in &result.outcomes {
        assert_eq!((outcome.status, code(outcome)), (ApplyStatus::Failed, "protected"), "{}", outcome.path);
    }
    assert!(exists(&canary));
    assert!(links.iter().all(|link| exists(link)));
}

#[test]
fn yellow_is_skipped_without_a_prompt_or_yes_and_honours_the_prompt() {
    let sb = sandbox();
    setup(&sb);
    let one = dir_with_file(&sb, "box-y1", 3);
    let two = dir_with_file(&sb, "box-y2", 3);
    let tiers = choices("test.cache", "yellow");
    let none = go(&sb, vec![finding("test.cache", &one, Tier::Yellow, 3)], Options { tiers: tiers.clone(), ..Options::default() });
    assert_eq!((none.outcomes[0].status, code(&none.outcomes[0])), (ApplyStatus::Skipped, "needs_confirmation"));
    assert!(exists(&one));
    let no = |_: &Finding| false;
    let declined = go(&sb, vec![finding("test.cache", &one, Tier::Yellow, 3)], Options { tiers: tiers.clone(), on_prompt: Some(&no), ..Options::default() });
    assert_eq!(code(&declined.outcomes[0]), "declined");
    assert!(exists(&one));
    let ok = |_: &Finding| true;
    let accepted = go(&sb, vec![finding("test.cache", &two, Tier::Yellow, 3)], Options { tiers, on_prompt: Some(&ok), ..Options::default() });
    assert_eq!(accepted.outcomes[0].status, ApplyStatus::Deleted);
    assert!(!exists(&two));
}

#[test]
fn a_yellow_finding_is_not_deleted_under_a_green_choice_without_confirmation() {
    let sb = sandbox();
    setup(&sb);
    let dir = dir_with_file(&sb, "box-ylw", 3);
    let result = go(&sb, vec![finding("test.cache", &dir, Tier::Yellow, 3)], Options { tiers: choices("test.cache", "green"), ..Options::default() });
    assert_eq!(code(&result.outcomes[0]), "needs_confirmation");
    assert!(exists(&dir));
}

#[test]
fn a_path_that_disappeared_is_skipped_not_reported_deleted() {
    let sb = sandbox();
    setup(&sb);
    let result = go(&sb, vec![finding("test.cache", &sb.path("box-gone"), Tier::Green, 9)], yes("test.cache"));
    let outcome = &result.outcomes[0];
    assert_eq!((outcome.status, code(outcome), outcome.bytes), (ApplyStatus::Skipped, "missing", 0));
    assert_eq!(result.deleted_bytes, 0);
}

#[test]
fn a_finding_nobody_selected_is_not_selected() {
    let sb = sandbox();
    setup(&sb);
    let dir = dir_with_file(&sb, "box-n", 3);
    let result = go(&sb, vec![finding("test.cache", &dir, Tier::Green, 3)], Options { assume_yes: true, ..Options::default() });
    assert_eq!(code(&result.outcomes[0]), "not_selected");
    assert!(exists(&dir));
}

#[test]
fn a_blocked_finding_is_not_deleted_even_with_yes() {
    let sb = sandbox();
    setup(&sb);
    let dir = dir_with_file(&sb, "box-b", 3);
    let mut blocked = finding("test.cache", &dir, Tier::Yellow, 3);
    blocked.blocked = true;
    blocked.note = vec![Reason::with("verify_failed", &[("cause", "git_dirty".to_string())])];
    let result = go(&sb, vec![blocked], yes("test.cache"));
    let outcome = &result.outcomes[0];
    assert_eq!((outcome.status, code(outcome)), (ApplyStatus::Skipped, "verify_failed"));
    assert_eq!(outcome.detail.as_ref().unwrap().params.as_ref().unwrap()["cause"], "git_dirty");
    assert!(exists(&dir));
}

#[test]
fn only_the_selected_paths_are_deleted_and_the_rest_is_skipped() {
    let sb = sandbox();
    setup(&sb);
    let a = dir_with_file(&sb, "box-1", 3);
    let b = dir_with_file(&sb, "box-2", 3);
    let only: HashSet<String> = HashSet::from([a.clone()]);
    let result = go(
        &sb,
        vec![finding("test.cache", &a, Tier::Green, 3), finding("test.cache", &b, Tier::Green, 3)],
        Options { only: Some(only), ..yes("test.cache") },
    );
    assert_eq!(result.outcomes[0].status, ApplyStatus::Deleted);
    assert_eq!(code(&result.outcomes[1]), "not_selected");
    assert!(!exists(&a));
    assert!(exists(&b));
    let none = go(&sb, vec![finding("test.cache", &b, Tier::Green, 3)], Options { only: Some(HashSet::new()), ..yes("test.cache") });
    assert_eq!(code(&none.outcomes[0]), "not_selected");
    assert!(exists(&b));
    let all = go(&sb, vec![finding("test.cache", &b, Tier::Green, 3)], yes("test.cache"));
    assert_eq!(all.outcomes[0].status, ApplyStatus::Deleted);
}

#[test]
fn a_selection_never_widens_past_the_safety_guards() {
    let sb = sandbox();
    setup(&sb);
    let red = sb.write("box-sel/Documents/keep.txt", 4);
    let docs = sb.path("box-sel/Documents");
    let only: HashSet<String> = HashSet::from([docs.clone()]);
    let result = go(&sb, vec![finding("test.cache", &docs, Tier::Green, 4)], Options { only: Some(only), ..yes("test.cache") });
    assert_eq!(result.outcomes[0].status, ApplyStatus::Failed);
    assert!(exists(&red));
}

#[test]
fn a_rule_whose_scope_reaches_the_children_of_home_is_refused_at_apply() {
    let sb = sandbox();
    sb.rules_for("evil", "green", "~/*");
    let keep = sb.write_home("my-project/data", 8);
    let dir = sb.home_path("my-project");
    let result = go(&sb, vec![finding("evil", &dir, Tier::Green, 8)], yes("evil"));
    assert_eq!((result.outcomes[0].status, code(&result.outcomes[0])), (ApplyStatus::Failed, "protected"));
    assert_eq!(result.deleted_bytes, 0);
    assert!(exists(&keep));
}

#[test]
fn a_system_territory_rule_is_refused_and_an_inside_home_rule_still_deletes() {
    let sb = sandbox();
    sb.rules(
        "- id: sys\n  tier: green\n  desc: s\n  paths: { all: \"/Library/Caches/dustless-none\" }\n- id: inside\n  tier: green\n  desc: i\n  paths: { all: \"~/.cache/x\" }\n",
    );
    let dir = dir_with_file(&sb, "box-sys", 3);
    let mut tiers = choices("sys", "green").unwrap();
    tiers.insert("inside".into(), "green".into());
    let refused = go(&sb, vec![finding("sys", &dir, Tier::Green, 3)], Options { tiers: Some(tiers.clone()), assume_yes: true, ..Options::default() });
    assert_eq!(code(&refused.outcomes[0]), "protected");
    assert!(exists(&dir));
    let inside = sb.write_home(".cache/x/f", 5);
    let target = sb.home_path(".cache/x");
    let done = go(&sb, vec![finding("inside", &target, Tier::Green, 5)], Options { tiers: Some(tiers), assume_yes: true, ..Options::default() });
    assert_eq!(done.outcomes[0].status, ApplyStatus::Deleted);
    assert!(!exists(&inside));
}

#[test]
fn a_rule_id_that_is_not_in_the_rule_set_is_skipped_never_deleted() {
    let sb = sandbox();
    setup(&sb);
    let dir = dir_with_file(&sb, "box-u", 3);
    let result = go(&sb, vec![finding("ghost", &dir, Tier::Green, 3)], yes("ghost"));
    assert_eq!((result.outcomes[0].status, code(&result.outcomes[0])), (ApplyStatus::Skipped, "unresolvable"));
    assert!(exists(&dir));
}

#[test]
fn nested_deleted_paths_are_counted_once() {
    let sb = sandbox();
    setup(&sb);
    sb.write("box-n/outer/inner/f", 100);
    sb.write("box-n/outer/g", 40);
    let outer = sb.path("box-n/outer");
    let inner = sb.path("box-n/outer/inner");
    let result = go(&sb, vec![finding("test.cache", &outer, Tier::Green, 140), finding("test.cache", &inner, Tier::Green, 100)], yes("test.cache"));
    assert_eq!(result.outcomes[0].status, ApplyStatus::Deleted);
    assert_eq!(code(&result.outcomes[1]), "missing");
    assert_eq!(result.deleted_bytes, 140);
}

#[test]
fn a_swap_for_a_symlink_into_a_red_directory_is_refused_and_the_payload_survives() {
    let sb = sandbox();
    setup(&sb);
    let src = dir_with_file(&sb, "box-r/src", 7);
    let red = sb.write("box-r/Documents/keep.txt", 4);
    let red_dir = sb.path("box-r/Documents");
    let swap = || {
        std::fs::remove_dir_all(&src).unwrap();
        symlink(&red_dir, &src).unwrap();
    };
    let result = go(&sb, vec![finding("test.cache", &src, Tier::Green, 7)], Options { before_delete: Some(&swap), ..yes("test.cache") });
    assert_eq!((result.outcomes[0].status, code(&result.outcomes[0])), (ApplyStatus::Failed, "red_list"));
    assert!(exists(&red));
}

#[test]
fn a_swap_for_a_symlink_to_another_directory_is_refused_as_changed() {
    let sb = sandbox();
    setup(&sb);
    let src = dir_with_file(&sb, "box-c/src", 7);
    let other = sb.write("box-c/other/data.txt", 7);
    let other_dir = sb.path("box-c/other");
    let swap = || {
        std::fs::remove_dir_all(&src).unwrap();
        symlink(&other_dir, &src).unwrap();
    };
    let result = go(&sb, vec![finding("test.cache", &src, Tier::Green, 7)], Options { before_delete: Some(&swap), ..yes("test.cache") });
    assert_eq!((result.outcomes[0].status, code(&result.outcomes[0])), (ApplyStatus::Failed, "changed"));
    assert!(exists(&other));
}

#[test]
fn a_symlinked_parent_is_refused_and_the_real_payload_survives() {
    let sb = sandbox();
    setup(&sb);
    let keep = sb.write("box-s/victim/keep.txt", 4);
    symlink(sb.path("box-s/victim"), sb.path("box-s/cache")).unwrap();
    let target = sb.path("box-s/cache/keep.txt");
    let result = go(&sb, vec![finding("test.cache", &target, Tier::Green, 4)], yes("test.cache"));
    assert_eq!((result.outcomes[0].status, code(&result.outcomes[0])), (ApplyStatus::Failed, "symlink"));
    assert!(exists(&keep));
}

#[test]
fn a_leaf_symlink_to_a_clean_directory_is_unlinked_and_the_target_survives() {
    let sb = sandbox();
    setup(&sb);
    let keep = sb.write("box-t/target/f", 4);
    symlink(sb.path("box-t/target"), sb.path("box-t/link")).unwrap();
    let spelled = format!("{}/", sb.path("box-t/link"));
    let result = go(&sb, vec![finding("test.cache", &spelled, Tier::Green, 4)], yes("test.cache"));
    assert_eq!(result.outcomes[0].status, ApplyStatus::Deleted);
    assert_eq!(result.outcomes[0].path, sb.path("box-t/link"));
    assert!(exists(&keep));
    assert!(!exists(&sb.path("box-t/link")));
}

fn aged(sb: &Sandbox, yaml: &str, rel: &str, days: f64) -> (String, f64) {
    sb.rules(yaml);
    let dir = dir_with_file(sb, rel, 10);
    stamp(&dir, days);
    let mtime = std::fs::metadata(&dir).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as f64;
    (dir, mtime)
}

fn scanned(rule: &str, path: &str, mtime: f64) -> Finding {
    let mut found = finding(rule, path, Tier::Green, 10);
    found.mtime = mtime;
    found
}

fn rule_yaml(sb: &Sandbox, id: &str, extra: &str, glob: &str) -> String {
    format!("- id: {id}\n  tier: green\n  desc: d\n  {extra}\n  paths: {{ all: {} }}\n", serde_json::to_string(&sb.path(glob)).unwrap())
}

#[test]
fn a_cache_touched_after_the_scan_is_not_deleted_and_an_untouched_one_is() {
    let sb = sandbox();
    let yaml = rule_yaml(&sb, "age.rule", "minAgeDays: 30", "box-*");
    let (dir, mtime) = aged(&sb, &yaml, "box-age", 40.0);
    let untouched = go(&sb, vec![scanned("age.rule", &dir, mtime)], yes("age.rule"));
    assert_eq!(untouched.outcomes[0].status, ApplyStatus::Deleted);
    let (dir, mtime) = aged(&sb, &yaml, "box-age2", 40.0);
    std::fs::write(format!("{dir}/fresh"), "new").unwrap();
    let touched = go(&sb, vec![scanned("age.rule", &dir, mtime)], yes("age.rule"));
    assert_eq!((touched.outcomes[0].status, code(&touched.outcomes[0])), (ApplyStatus::Skipped, "revalidate_age"));
    assert!(exists(&format!("{dir}/f")));
}

#[test]
fn stale_days_refuses_a_young_cache_and_lets_an_old_one_through() {
    let sb = sandbox();
    let yaml = rule_yaml(&sb, "stale.rule", "staleDays: 14", "box-*");
    let (young, mtime) = aged(&sb, &yaml, "box-young", 2.0);
    let refused = go(&sb, vec![scanned("stale.rule", &young, mtime)], yes("stale.rule"));
    assert_eq!(code(&refused.outcomes[0]), "stale_days");
    assert!(exists(&young));
    let (old, mtime) = aged(&sb, &yaml, "box-old", 30.0);
    let done = go(&sb, vec![scanned("stale.rule", &old, mtime)], yes("stale.rule"));
    assert_eq!(done.outcomes[0].status, ApplyStatus::Deleted);
}

fn git_fixture(sb: &Sandbox, name: &str) -> String {
    let yaml = rule_yaml(sb, "git.rule", "gitClean: true", "box-*/data");
    sb.rules(&yaml);
    sb.write(&format!("{name}/tracked"), 3);
    std::fs::write(sb.path(&format!("{name}/.gitignore")), "data/\n").unwrap();
    let repo = sb.path(name);
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "x"]);
    dir_with_file(sb, &format!("{name}/data"), 9)
}

#[test]
fn git_clean_refuses_a_path_in_a_dirty_repository() {
    let sb = sandbox();
    let data = git_fixture(&sb, "box-git");
    let clean = go(&sb, vec![finding("git.rule", &data, Tier::Green, 9)], yes("git.rule"));
    assert_eq!(clean.outcomes[0].status, ApplyStatus::Deleted);
    let data = dir_with_file(&sb, "box-git/data", 9);
    sb.write("box-git/dirty.txt", 1);
    let dirty = go(&sb, vec![finding("git.rule", &data, Tier::Green, 9)], yes("git.rule"));
    let outcome = &dirty.outcomes[0];
    assert_eq!(code(outcome), "revalidate_verify");
    assert_eq!(outcome.detail.as_ref().unwrap().params.as_ref().unwrap()["cause"], "git_dirty");
    assert!(exists(&data));
}

#[test]
fn a_broken_git_config_cannot_verify_and_the_finding_is_not_deleted() {
    let sb = sandbox();
    let data = git_fixture(&sb, "box-bg");
    std::fs::write(sb.path("box-bg/.git/config"), "[core\n  broken").unwrap();
    let result = go(&sb, vec![finding("git.rule", &data, Tier::Green, 9)], yes("git.rule"));
    assert_eq!(code(&result.outcomes[0]), "revalidate_verify");
    assert!(exists(&data));
}

#[test]
fn a_gradle_cache_a_project_started_using_after_the_scan_is_not_deleted() {
    let sb = sandbox();
    sb.write_home(".gradle/caches/7.6/f", 10);
    let target = sb.home_path(".gradle/caches/7.6");
    stamp(&target, 60.0);
    let mtime = std::fs::metadata(&target).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as f64;
    sb.write_home("proj/settings.gradle", 0);
    std::fs::create_dir_all(sb.home_path("proj/gradle/wrapper")).unwrap();
    std::fs::write(
        sb.home_path("proj/gradle/wrapper/gradle-wrapper.properties"),
        "distributionUrl=https\\://services.gradle.org/distributions/gradle-7.6-bin.zip\n",
    )
    .unwrap();
    let mut found = finding("gradle.version_cache", &target, Tier::Green, 10);
    found.mtime = mtime;
    let result = go(&sb, vec![found], yes("gradle.version_cache"));
    let outcome = &result.outcomes[0];
    assert_eq!((outcome.status, code(outcome)), (ApplyStatus::Skipped, "revalidate_verify"));
    assert_eq!(outcome.detail.as_ref().unwrap().params.as_ref().unwrap()["cause"], "gradle_used");
    assert!(exists(&target));
}
