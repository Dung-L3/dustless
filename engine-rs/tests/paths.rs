mod common;
use common::*;
use dustless::guard::{Refusal, RealGuard, is_home_or_ancestor, is_protected_path, is_red, real_guard};
use dustless::pattern::{Kind, expand, glob_match, pattern_verdict, patterns_verdict, resolve_pattern};
use dustless::rules::load_rules;
use dustless::pattern::paths_for_rule;
use dustless::util::{Ctx, basename, dirname, join, resolve};
use std::os::unix::fs::symlink;

fn ctx() -> Ctx {
    Ctx { home: "/Users/tester".to_string(), xdg_config_home: None }
}

fn kind(pattern: &str) -> Option<Kind> {
    pattern_verdict(&ctx(), pattern).err().map(|r| r.kind)
}

#[test]
fn red_list_blocks_protected_paths() {
    for path in [
        "/Users/a/Library/Keychains",
        "/Users/a/Library/Mail",
        "/Users/a/Library/Mail/V10/x",
        "/Users/a/Documents",
        "/Users/a/Documents/x/y",
        "/Users/a/Desktop",
        "/Users/a/.git/config",
        "/Users/a/proj/.git",
        "/Users/a/DocumentsBackup",
        "/Users/a/Library//Application Support//com.apple.Photos",
        "/Users/a/Library/Application Support/com.apple.photos/",
        "/Users/a/Library/Mobile Documents/x",
        "/Users/a/Library/CloudStorage/Dropbox",
        "/Users/a/.Trash/old",
        "/Users/a/Library/Containers/com.apple.mail",
        "/Users/a/lib/db-wal",
        "/Users/a/Library/Preferences",
        "/Users/a/Library/Group Containers/x/com~apple~CloudDocs/y",
        "/Volumes/Backup/com.apple.TimeMachine.localsnapshots/x",
        "C:\\Users\\a\\Documents\\x",
    ] {
        assert!(is_red(path), "{path}");
    }
}

#[test]
fn red_list_allows_ordinary_caches() {
    for path in [
        "/Users/a/.npm/_cacache",
        "/Users/a/Library/Caches/Homebrew",
        "/Users/a/Library/Preferences/foo",
        "/Users/a/Library/Application Support/com.example.app",
        "/Users/a/data-wal/tmp",
        "/Users/a/.cache/uv",
        "/Users/a/Library/Containers/com.docker.docker",
    ] {
        assert!(!is_red(path), "{path}");
    }
}

#[test]
fn red_list_is_case_insensitive_and_separator_tolerant() {
    assert!(is_red("/users/a/library/application support/com.apple.photos"));
    assert!(is_red("/Users/a/DOCUMENTS/"));
    assert!(is_red("/Users/a/Mail//"));
    assert!(is_red("/Users/a/Library/mobile documents/x"));
}

#[test]
fn a_rule_that_reaches_home_or_an_ancestor_is_refused() {
    for pattern in ["~", "/", "/Users", "~/..", "/Users/tester"] {
        assert_eq!(kind(pattern), Some(Kind::Protected), "{pattern}");
    }
}

#[test]
fn a_wildcard_that_lands_on_a_direct_child_of_home_is_refused() {
    for pattern in ["~/*", "~/*.txt", "/Users/*", "~/foo/../*"] {
        assert_eq!(kind(pattern), Some(Kind::Protected), "{pattern}");
    }
}

#[test]
fn a_rule_that_names_a_path_below_home_is_accepted() {
    for pattern in ["~/.cache/x", "~/x", "~/*/node_modules", "~/*/*/build", "~/.android/avd/*.avd"] {
        assert_eq!(kind(pattern), None, "{pattern}");
    }
}

#[test]
fn a_rule_outside_home_is_accepted_unless_it_is_system_territory() {
    assert_eq!(kind("/opt/homebrew/var/homebrew/cache"), None);
    assert_eq!(kind("/tmp/x"), None);
    for pattern in ["/System/Library/Caches", "/usr/local/x", "/Library/Caches/x", "/Applications/Foo.app", "/bin/x", "/sbin"] {
        assert_eq!(kind(pattern), Some(Kind::Protected), "{pattern}");
    }
}

#[test]
fn a_pattern_that_escapes_home_through_dotdot_is_refused() {
    assert_eq!(kind("~/../other/x"), Some(Kind::Protected));
    assert_eq!(kind("~/x/*/../y"), Some(Kind::Unsupported));
}

#[test]
fn the_verdict_separates_protected_from_unsupported() {
    assert_eq!(kind("~/a/**/b"), Some(Kind::Unsupported));
    assert_eq!(kind("~/a/b/c/d/e/f/g/h/i/j/k/l/m"), Some(Kind::Unsupported));
    assert_eq!(kind("~"), Some(Kind::Protected));
}

#[test]
fn a_list_of_paths_is_checked_entry_by_entry() {
    let good = "~/.cache/a".to_string();
    let bad = "~/*".to_string();
    assert!(patterns_verdict(&ctx(), &[good.clone(), good.clone()]).is_ok());
    assert!(patterns_verdict(&ctx(), &[good, bad]).is_err());
}

#[test]
fn volume_roots_are_refused_and_directories_inside_a_volume_are_not() {
    for pattern in ["/Volumes", "/Volumes/*", "/Volumes/Backup"] {
        assert_eq!(kind(pattern), Some(Kind::Protected), "{pattern}");
    }
    assert_eq!(kind("/Volumes/Backup/cache"), None);
}

#[test]
fn another_users_home_is_system_territory_on_macos() {
    if cfg!(target_os = "macos") {
        assert_eq!(kind("/Users/someone-else/.cache/x"), Some(Kind::Protected));
        assert_eq!(kind("/users/tester/.cache/x"), None);
    }
}

#[test]
fn every_shipped_rule_passes_the_scope_check() {
    let sb = sandbox();
    for rule in load_rules(&sb.ctx, None).unwrap() {
        assert!(patterns_verdict(&sb.ctx, &paths_for_rule(&rule)).is_ok(), "{}", rule.id);
    }
}

#[test]
fn expand_replaces_a_leading_tilde_only() {
    let ctx = ctx();
    assert_eq!(expand(&ctx, "~"), "/Users/tester");
    assert_eq!(expand(&ctx, "~/x"), "/Users/tester/x");
    assert_eq!(expand(&ctx, "~x/y"), "~x/y");
    assert_eq!(expand(&ctx, "/a/~/b"), "/a/~/b");
}

#[test]
fn glob_segments_match_the_segment_only() {
    assert!(glob_match("*", "anything"));
    assert!(glob_match("*.avd", "pixel.avd"));
    assert!(!glob_match("*.avd", "pixel.avd.bak"));
    assert!(glob_match("a*b*c", "aXbYc"));
    assert!(!glob_match("a*b*c", "aXcYb"));
    assert!(glob_match("exact", "exact"));
    assert!(!glob_match("exact", "exact2"));
    assert!(glob_match("a*a", "aa"));
    assert!(!glob_match("a*a", "a"));
}

fn tree(sb: &Sandbox, files: &[&str]) {
    for file in files {
        sb.write_home(file, 10);
    }
}

#[test]
fn one_wildcard_level_lists_the_direct_children() {
    let sb = sandbox();
    tree(&sb, &["a/node_modules/x", "b/node_modules/x", "c/other/x"]);
    let got = resolve_pattern(&sb.ctx, "~/*/node_modules", 20_000);
    assert_eq!(got.paths, vec![sb.home_path("a/node_modules"), sb.home_path("b/node_modules")]);
    assert!(got.error.is_none());
}

#[test]
fn two_and_three_wildcard_levels_reach_deeper_directories() {
    let sb = sandbox();
    tree(&sb, &["w/a/node_modules/x", "w/b/node_modules/x", "w/a/z/build/x", "top/build/x", "k/l/m/build/x"]);
    assert_eq!(resolve_pattern(&sb.ctx, "~/*/*/node_modules", 20_000).paths.len(), 2);
    assert!(resolve_pattern(&sb.ctx, "~/*/*/build", 20_000).paths.is_empty());
    assert_eq!(resolve_pattern(&sb.ctx, "~/*/*/*/build", 20_000).paths, vec![sb.home_path("k/l/m/build"), sb.home_path("w/a/z/build")]);
    assert_eq!(resolve_pattern(&sb.ctx, "~/*/build", 20_000).paths, vec![sb.home_path("top/build")]);
}

#[test]
fn a_red_child_is_skipped_before_a_glob_traverses_it() {
    let sb = sandbox();
    tree(&sb, &["Desktop/p/node_modules/x", "Downloads/p/node_modules/x", "Library/CloudStorage/p/node_modules/x", "Caches/p/node_modules/x"]);
    let got = resolve_pattern(&sb.ctx, "~/*/*/node_modules", 20_000);
    assert_eq!(got.paths, vec![sb.home_path("Caches/p/node_modules")]);
}

#[test]
fn a_wildcard_inside_a_segment_matches_that_segment_only() {
    let sb = sandbox();
    tree(&sb, &[".android/avd/a.avd/x", ".android/avd/b.avd/x", ".android/avd/c.ini"]);
    let got = resolve_pattern(&sb.ctx, "~/.android/avd/*.avd", 20_000);
    assert_eq!(got.paths, vec![sb.home_path(".android/avd/a.avd"), sb.home_path(".android/avd/b.avd")]);
}

#[test]
fn a_pattern_with_no_match_is_empty_and_not_an_error() {
    let sb = sandbox();
    tree(&sb, &["a/other/x"]);
    let got = resolve_pattern(&sb.ctx, "~/*/node_modules", 20_000);
    assert!(got.paths.is_empty());
    assert!(got.error.is_none());
}

#[test]
fn a_missing_base_directory_is_reported_as_absent() {
    let sb = sandbox();
    let glob = resolve_pattern(&sb.ctx, "~/missing/*", 20_000);
    assert_eq!(glob.error.unwrap().0, "ENOENT");
    let plain = resolve_pattern(&sb.ctx, "~/missing/dir", 20_000);
    assert_eq!(plain.error.unwrap().0, "ENOENT");
}

#[test]
fn the_entry_budget_is_reported_instead_of_silently_truncating() {
    let sb = sandbox();
    tree(&sb, &["a/x", "b/x", "c/x", "d/x"]);
    assert_eq!(resolve_pattern(&sb.ctx, "~/*", 3).error.unwrap().0, "EBUDGET");
    assert!(resolve_pattern(&sb.ctx, "~/*", 4).error.is_none());
}

#[test]
fn a_pattern_never_matches_outside_its_own_shape() {
    let sb = sandbox();
    tree(&sb, &["a/node_modules/x", "a/b/c/node_modules/x"]);
    assert_eq!(resolve_pattern(&sb.ctx, "~/*/*/node_modules", 20_000).paths, Vec::<String>::new());
    assert_eq!(resolve_pattern(&sb.ctx, "~/*/node_modules", 20_000).paths, vec![sb.home_path("a/node_modules")]);
}

#[test]
fn home_and_its_ancestors_are_recognised_and_folded_where_the_filesystem_is_case_insensitive() {
    let ctx = ctx();
    for path in ["/Users/tester", "/Users", "/"] {
        assert!(is_home_or_ancestor(&ctx, path), "{path}");
    }
    for path in ["/USERS/TESTER", "/users"] {
        assert_eq!(is_home_or_ancestor(&ctx, path), cfg!(target_os = "macos"), "{path}");
    }
    assert!(!is_home_or_ancestor(&ctx, "/Users/tester/x"));
    assert!(!is_home_or_ancestor(&ctx, "/Users/tester2"));
}

#[test]
fn real_guard_refuses_home_its_parent_and_the_root() {
    let sb = sandbox();
    assert_eq!(real_guard(&sb.ctx, &sb.ctx.home), RealGuard::Refused(Refusal::Protected));
    let parent = sb.home.parent().unwrap().to_string_lossy().into_owned();
    assert_eq!(real_guard(&sb.ctx, &parent), RealGuard::Refused(Refusal::Protected));
    assert_eq!(real_guard(&sb.ctx, "/"), RealGuard::Refused(Refusal::Protected));
    assert!(is_protected_path(&sb.ctx, &sb.ctx.home));
    assert!(!is_protected_path(&sb.ctx, &sb.path("elsewhere")));
}

#[test]
fn real_guard_refuses_a_symlink_into_a_red_directory_and_a_symlinked_parent() {
    let sb = sandbox();
    sb.write("Documents/keep.txt", 4);
    sb.write("victim/keep.txt", 4);
    sb.write("plain/file", 4);
    symlink(sb.path("Documents"), sb.path("leaf-red")).unwrap();
    symlink(sb.path("victim"), sb.path("link")).unwrap();
    assert_eq!(real_guard(&sb.ctx, &sb.path("leaf-red")), RealGuard::Refused(Refusal::Red));
    assert_eq!(real_guard(&sb.ctx, &sb.path("link/keep.txt")), RealGuard::Refused(Refusal::Symlinked));
    assert_eq!(real_guard(&sb.ctx, &sb.path("link/missing")), RealGuard::Refused(Refusal::Symlinked));
    assert!(matches!(real_guard(&sb.ctx, &sb.path("link")), RealGuard::Real(_)));
    assert!(matches!(real_guard(&sb.ctx, &sb.path("plain/file")), RealGuard::Real(_)));
}

#[test]
fn real_guard_refuses_a_missing_path_below_a_dangling_symlink() {
    let sb = sandbox();
    symlink(sb.path("nowhere"), sb.path("dangling")).unwrap();
    assert_eq!(real_guard(&sb.ctx, &sb.path("dangling/x")), RealGuard::Refused(Refusal::Symlinked));
}

#[test]
fn a_firmlink_alias_is_not_mistaken_for_a_symlink() {
    if cfg!(target_os = "macos") {
        let sb = sandbox();
        sb.write("plain/file", 4);
        let path = sb.path("plain/file");
        assert!(path.starts_with("/var/") || path.starts_with("/private/") || path.starts_with("/tmp"));
        assert!(matches!(real_guard(&sb.ctx, &path), RealGuard::Real(_)));
    }
}

#[test]
fn path_helpers_follow_node_path_semantics() {
    assert_eq!(dirname("/"), "/");
    assert_eq!(dirname("/a"), "/");
    assert_eq!(dirname("/a/b"), "/a");
    assert_eq!(dirname("/a/b/"), "/a");
    assert_eq!(basename("/a/b/"), "b");
    assert_eq!(basename("/"), "");
    assert_eq!(join("/", "x"), "/x");
    assert_eq!(join("/a", "x"), "/a/x");
    assert_eq!(resolve("/a/./b/../c//d/"), "/a/c/d");
    assert_eq!(resolve("/.."), "/");
}

#[test]
fn secrets_and_apple_app_data_under_a_home_directory_are_red() {
    for path in [
        "/Users/a/.ssh",
        "/Users/a/.ssh/id_ed25519",
        "/Users/a/.gnupg/",
        "/Users/a/.aws/credentials",
        "/Users/a/.azure",
        "/Users/a/.kube/config",
        "/Users/a/.docker/config.json",
        "/Users/a/.netrc",
        "/Users/a/.password-store/x.gpg",
        "/Users/a/.config/gh/hosts.yml",
        "/Users/a/.config/gcloud",
        "/Users/a/Library/Accounts",
        "/Users/a/Library/Cookies/Cookies.binarycookies",
        "/Users/a/Library/Safari/History.db",
        "/Users/a/Library/Group Containers/group.com.apple.notes",
        "/users/a/library/group containers/group.com.apple.notes/x",
        "/home/a/.ssh/known_hosts",
        "C:/Users/a/.ssh/id_rsa",
        "/Users/a//.ssh//",
    ] {
        assert!(is_red(path), "{path}");
    }
    for path in [
        "/Users/a/.sshx",
        "/Users/a/project/.ssh-cache",
        "/tmp/.ssh",
        "/Users/a/.config/ghostty",
        "/Users/a/Library/Caches/com.apple.Safari.x/.cache",
        "/Users/a/Library/Group Containers/group.com.example.app",
        "/Users/a/.gradle/caches/8.12",
        "/Users/a/.dockerignore",
    ] {
        assert!(!is_red(path), "{path}");
    }
}
