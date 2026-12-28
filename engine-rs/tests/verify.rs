mod common;
use common::*;
use dustless::rules::load_rules;
use dustless::types::Rule;
use dustless::verify::git::{find_repo_root, git_clean, git_ignored};
use dustless::verify::gradle::{discover_project_roots, gradle_version_unused};
use dustless::verify::node::is_live_dependency_tree;
use dustless::verify::verify;
use std::os::unix::fs::symlink;

fn wrapper(sb: &Sandbox, project: &str, version: &str) {
    let path = sb.home_path(&format!("{project}/gradle/wrapper/gradle-wrapper.properties"));
    std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
    std::fs::write(path, format!("distributionUrl=https\\://services.gradle.org/distributions/gradle-{version}-bin.zip\n")).unwrap();
}

fn unused(sb: &Sandbox, version: &str) -> dustless::verify::VerifyResult {
    gradle_version_unused(&sb.ctx, version, None)
}

#[test]
fn roots_are_discovered_from_markers_not_from_hardcoded_folder_names() {
    let sb = sandbox();
    sb.write_home("anything/at/depth/package.json", 2);
    sb.write_home("other/settings.gradle", 0);
    sb.write_home("Library/Foo/package.json", 2);
    sb.write_home("node_modules/pkg/package.json", 2);
    let roots = discover_project_roots(&sb.ctx.home, 5);
    assert!(roots.contains(&sb.home_path("anything/at/depth")));
    assert!(roots.contains(&sb.home_path("other")));
    assert!(roots.iter().all(|r| !r.contains("/Library/") && !r.contains("node_modules")));
}

#[test]
fn an_unused_cache_version_is_safe_and_a_used_one_is_not() {
    let sb = sandbox();
    sb.write_home("proj/settings.gradle", 0);
    wrapper(&sb, "proj", "7.6");
    let safe = unused(&sb, "8.5");
    assert!(safe.ok);
    assert_eq!(safe.params.as_ref().unwrap()["scanned"], "1");
    let used = unused(&sb, "7.6");
    assert!(!used.ok);
    assert_eq!(used.cause.as_deref(), Some("gradle_used"));
    assert!(used.params.as_ref().unwrap()["projects"].ends_with("/proj"));
    assert_eq!(used.params.as_ref().unwrap()["version"], "7.6");
}

#[test]
fn a_wrapper_buried_in_build_output_is_excluded() {
    let sb = sandbox();
    sb.write_home("proj/settings.gradle", 0);
    wrapper(&sb, "proj/build/ios/SourcePackages/checkouts/x", "6.1");
    wrapper(&sb, "proj/node_modules/dep", "6.2");
    assert!(unused(&sb, "6.1").ok);
    assert!(unused(&sb, "6.2").ok);
}

#[test]
fn gradle_properties_and_build_gradle_overrides_pin_the_version() {
    let sb = sandbox();
    sb.write_home("a/settings.gradle", 0);
    wrapper(&sb, "a", "7.0");
    std::fs::write(sb.home_path("a/gradle.properties"), "distributionUrl=gradle-8.9-all.zip\n").unwrap();
    assert!(!unused(&sb, "8.9").ok);
    assert!(unused(&sb, "7.0").ok);
    sb.write_home("b/package.json", 2);
    std::fs::write(sb.home_path("b/build.gradle"), "x\nsomething gradle-6.5-bin.zip\n").unwrap();
    assert!(!unused(&sb, "6.5").ok);
}

#[test]
fn the_project_list_is_capped_at_five_with_a_remainder() {
    let sb = sandbox();
    for index in 0..7 {
        sb.write_home(&format!("p{index}/package.json"), 2);
        wrapper(&sb, &format!("p{index}"), "5.5");
    }
    let used = unused(&sb, "5.5");
    assert!(used.params.as_ref().unwrap()["projects"].ends_with("(+2 more)"));
}

#[test]
fn the_search_is_bounded_by_depth() {
    let sb = sandbox();
    sb.write_home("proj/package.json", 2);
    let deep = (0..14).map(|n| format!("d{n}")).collect::<Vec<_>>().join("/");
    wrapper(&sb, &format!("proj/{deep}"), "4.4");
    assert!(unused(&sb, "4.4").ok);
}

fn repo(sb: &Sandbox, name: &str) -> String {
    let dir = sb.write_home(&format!("{name}/tracked.txt"), 5);
    let dir = std::path::Path::new(&dir).parent().unwrap().to_string_lossy().into_owned();
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    dir
}

#[test]
fn find_repo_root_walks_up_and_gives_up_outside_a_repo() {
    let sb = sandbox();
    let dir = repo(&sb, "r");
    std::fs::create_dir_all(format!("{dir}/a/b")).unwrap();
    assert_eq!(find_repo_root(&format!("{dir}/a/b")), Some(dir.clone()));
    assert_eq!(find_repo_root(&sb.mkdir("plain")), None);
}

#[test]
fn a_clean_repository_passes_and_changes_fail() {
    let sb = sandbox();
    let dir = repo(&sb, "r");
    assert!(git_clean(&dir).ok);
    std::fs::write(format!("{dir}/tracked.txt"), "changed").unwrap();
    assert_eq!(git_clean(&dir).cause.as_deref(), Some("git_dirty"));
    git(&dir, &["checkout", "--", "tracked.txt"]);
    std::fs::write(format!("{dir}/new.txt"), "n").unwrap();
    assert_eq!(git_clean(&dir).cause.as_deref(), Some("git_dirty"));
}

#[test]
fn a_commit_without_upstream_is_not_dirty_and_an_unpushed_one_is() {
    let sb = sandbox();
    let dir = repo(&sb, "r");
    assert!(git_clean(&dir).ok);
    let remote = sb.mkdir("remote.git");
    git(&remote, &["init", "-q", "--bare"]);
    git(&dir, &["remote", "add", "origin", &remote]);
    git(&dir, &["push", "-q", "-u", "origin", "HEAD"]);
    assert!(git_clean(&dir).ok);
    std::fs::write(format!("{dir}/more.txt"), "m").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "more"]);
    assert_eq!(git_clean(&dir).cause.as_deref(), Some("git_unpushed"));
}

#[test]
fn an_in_progress_merge_or_rebase_fails() {
    let sb = sandbox();
    let dir = repo(&sb, "r");
    std::fs::write(format!("{dir}/.git/MERGE_HEAD"), "x").unwrap();
    let merge = git_clean(&dir);
    assert_eq!(merge.cause.as_deref(), Some("git_in_progress"));
    assert_eq!(merge.params.unwrap()["marker"], "MERGE_HEAD");
    std::fs::remove_file(format!("{dir}/.git/MERGE_HEAD")).unwrap();
    std::fs::create_dir_all(format!("{dir}/.git/rebase-merge")).unwrap();
    assert_eq!(git_clean(&dir).params.unwrap()["marker"], "rebase-merge");
}

#[test]
fn a_directory_outside_any_repository_passes() {
    let sb = sandbox();
    assert!(git_clean(&sb.mkdir("plain")).ok);
    assert!(git_ignored(&sb.mkdir("plain")).ok);
}

#[test]
fn check_ignore_allows_a_tracked_path_and_refuses_an_ignored_one() {
    let sb = sandbox();
    let dir = repo(&sb, "r");
    std::fs::write(format!("{dir}/.gitignore"), "ignored/\n").unwrap();
    std::fs::create_dir_all(format!("{dir}/ignored")).unwrap();
    assert!(git_ignored(&format!("{dir}/tracked.txt")).ok);
    assert_eq!(git_ignored(&format!("{dir}/ignored")).cause.as_deref(), Some("git_ignored"));
}

#[test]
fn a_broken_git_config_cannot_be_verified_and_the_path_is_blocked() {
    let sb = sandbox();
    let dir = repo(&sb, "r");
    std::fs::write(format!("{dir}/.git/config"), "[core\n  broken").unwrap();
    assert_eq!(git_ignored(&format!("{dir}/tracked.txt")).cause.as_deref(), Some("git_unverifiable_ignore"));
    assert_eq!(git_clean(&dir).cause.as_deref(), Some("git_unverifiable"));
}

fn rule_with(sb: &Sandbox, id: &str) -> Rule {
    load_rules(&sb.ctx, None).unwrap().into_iter().find(|r| r.id == id).unwrap()
}

#[test]
fn a_rule_without_require_verify_needs_no_verification_and_gradle_checks_the_basename() {
    let sb = sandbox();
    assert!(verify(&sb.ctx, &rule_with(&sb, "bun.cache"), "/nowhere", false).ok);
    sb.write_home("proj/package.json", 2);
    wrapper(&sb, "proj", "7.6");
    let rule = rule_with(&sb, "gradle.version_cache");
    assert!(!verify(&sb.ctx, &rule, "/anywhere/7.6", true).ok);
    assert!(verify(&sb.ctx, &rule, "/anywhere/8.5", true).ok);
}

#[test]
fn a_dependency_tree_without_a_parent_manifest_is_not_live() {
    let sb = sandbox();
    sb.write("a/node_modules/x", 3);
    assert!(!is_live_dependency_tree(&sb.path("a/node_modules")));
    sb.write("a/package.json", 3);
    assert!(is_live_dependency_tree(&sb.path("a/node_modules")));
}

#[test]
fn a_stale_install_marker_makes_the_tree_not_live() {
    let sb = sandbox();
    sb.write("a/node_modules/.package-lock.json", 3);
    sb.write("a/package.json", 3);
    stamp(&sb.path("a/node_modules"), 30.0);
    assert!(!is_live_dependency_tree(&sb.path("a/node_modules")));
    stamp(&sb.path("a/package.json"), 60.0);
    assert!(is_live_dependency_tree(&sb.path("a/node_modules")));
}

#[test]
fn a_symlinked_manifest_directory_still_resolves_through_the_link() {
    let sb = sandbox();
    sb.write("real/package.json", 3);
    sb.mkdir("real/node_modules");
    symlink(sb.path("real"), sb.path("alias")).unwrap();
    assert!(is_live_dependency_tree(&sb.path("alias/node_modules")));
}
