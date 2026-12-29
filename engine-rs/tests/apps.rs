#![cfg(target_os = "macos")]
mod common;
use common::*;
use dustless::apps::{AppInfo, list_apps};
use dustless::uninstall::{Options, Report, Status, uninstall, uninstall_related};
use std::fs;
use std::os::unix::fs::PermissionsExt;

fn plist(id: &str, name: &str, display: Option<&str>) -> String {
    let shown = display.map(|d| format!("<key>CFBundleDisplayName</key><string>{d}</string>")).unwrap_or_default();
    format!("<?xml version=\"1.0\"?>\n<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string><key>CFBundleName</key><string>{name}</string>{shown}</dict></plist>")
}

fn make_app(dir: &str, id: &str, name: &str) -> String {
    let app = format!("{dir}/{name}.app");
    fs::create_dir_all(format!("{app}/Contents/MacOS")).unwrap();
    fs::write(format!("{app}/Contents/Info.plist"), plist(id, name, None)).unwrap();
    fs::write(format!("{app}/Contents/MacOS/{name}"), "#!/bin/sh\n").unwrap();
    app
}

fn leftover(home: &str, id: &str, rel: &str) -> String {
    let full = format!("{home}/Library/{}", rel.replace("{id}", id));
    if full.ends_with(".plist") || full.ends_with(".binarycookies") {
        fs::create_dir_all(std::path::Path::new(&full).parent().unwrap()).unwrap();
        fs::write(&full, "leftover data").unwrap();
    } else {
        fs::create_dir_all(&full).unwrap();
        fs::write(format!("{full}/cache.bin"), vec![0x55u8; 512]).unwrap();
    }
    full
}

const ALL_LEFTOVERS: [&str; 12] = [
    "Application Support/{id}",
    "Caches/{id}",
    "Preferences/{id}.plist",
    "Logs/{id}",
    "Saved Application State/{id}.savedState",
    "Containers/{id}",
    "Group Containers/{id}",
    "WebKit/{id}",
    "HTTPStorages/{id}",
    "Application Scripts/{id}",
    "LaunchAgents/{id}.plist",
    "Cookies/{id}.binarycookies",
];

fn inventory(sb: &Sandbox) -> Vec<AppInfo> {
    list_apps(&sb.ctx.home, Some(&[sb.home_path("Applications")]))
}

fn find(apps: &[AppInfo], id: &str) -> AppInfo {
    apps.iter().find(|app| app.bundle_id == id).unwrap_or_else(|| panic!("no app {id}")).clone()
}

fn request(sb: &Sandbox, app: &AppInfo, related: Vec<String>) -> Options<'static> {
    let mut opts = Options::new(&app.path);
    opts.confirm = true;
    opts.related_paths = related;
    opts.app_dirs = Some(vec![sb.home_path("Applications")]);
    opts
}

fn code(report: &Report) -> &str {
    report.outcomes[0].detail.as_ref().unwrap().code.as_str()
}

fn gone(path: &str) -> bool {
    !exists(path)
}

fn fixture(sb: &Sandbox, id: &str, name: &str) -> AppInfo {
    make_app(&sb.home_path("Applications"), id, name);
    find(&inventory(sb), id)
}

#[test]
fn the_inventory_reads_bundle_id_name_and_the_twelve_related_templates() {
    let sb = sandbox();
    let dir = sb.home_path("Applications");
    let app = make_app(&dir, "com.example.myapp", "MyApp");
    fs::write(format!("{app}/Contents/Info.plist"), plist("com.example.myapp", "MyApp", Some("MyApp Display"))).unwrap();
    fs::write(format!("{app}/Contents/Resources.bin"), vec![0x42u8; 100 * 1024]).unwrap();
    for rel in ALL_LEFTOVERS {
        leftover(&sb.ctx.home, "com.example.myapp", rel);
    }
    make_app(&dir, "com.example.other", "OtherApp");
    let apps = inventory(&sb);
    assert_eq!(apps.len(), 2);
    let mine = find(&apps, "com.example.myapp");
    assert_eq!(mine.name, "MyApp Display");
    assert_eq!(mine.path, format!("{dir}/MyApp.app"));
    assert!(mine.bytes > 0);
    assert_eq!(mine.related_paths.len(), 12);
    assert_eq!(mine.related.len(), 12);
    assert!(mine.related.iter().all(|item| item.bytes.unwrap_or(0) > 0));
    assert!(mine.related_paths.iter().all(|path| path.contains("com.example.myapp")));
    let categories: std::collections::BTreeSet<&str> = mine.related.iter().map(|item| item.category).collect();
    assert_eq!(categories, ["cache", "config", "diagnostic", "integration", "user-data"].into_iter().collect());
    assert!(!mine.protected);
    assert!(find(&apps, "com.example.other").related_paths.is_empty());
}

#[test]
fn the_inventory_json_keeps_the_swift_contract_keys() {
    let sb = sandbox();
    make_app(&sb.home_path("Applications"), "com.example.keys", "Keys");
    leftover(&sb.ctx.home, "com.example.keys", "Caches/{id}");
    let out = sb.cli_with(&["apps", "--json"], &[("DUSTLESS_UI_TESTING", "1")]);
    let body = json(&out);
    let app = &body[0];
    let keys: Vec<&str> = app.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["bundleId", "bytes", "name", "path", "protected", "related", "relatedPaths"]);
    let item = &app["related"][0];
    assert_eq!(item["kind"], "caches");
    assert_eq!(item["category"], "cache");
    assert!(item["bytes"].is_number());
}

#[test]
fn a_binary_info_plist_is_read_through_plutil() {
    let sb = sandbox();
    let app = make_app(&sb.home_path("Applications"), "com.example.binary", "Binary");
    let status = std::process::Command::new("/usr/bin/plutil").args(["-convert", "binary1", &format!("{app}/Contents/Info.plist")]).status().unwrap();
    assert!(status.success());
    assert!(inventory(&sb).iter().any(|a| a.bundle_id == "com.example.binary"));
}

#[test]
fn an_apple_bundle_is_protected_and_refused() {
    let sb = sandbox();
    let target = fixture(&sb, "com.apple.fake", "Fake Apple");
    assert!(target.protected);
    let report = uninstall(&sb.ctx, &request(&sb, &target, vec![]));
    assert_eq!(report.summary.failed, 1);
    assert_eq!(code(&report), "system_app");
    assert!(exists(&target.path));
}

#[test]
fn uninstall_refuses_without_confirm_and_counts_every_path() {
    let sb = sandbox();
    leftover(&sb.ctx.home, "com.example.myapp", "Caches/{id}");
    let target = fixture(&sb, "com.example.myapp", "MyApp");
    let mut opts = request(&sb, &target, target.related_paths.clone());
    opts.confirm = false;
    let report = uninstall(&sb.ctx, &opts);
    assert_eq!(report.summary.failed as usize, 1 + target.related_paths.len());
    assert_eq!(code(&report), "confirm_required");
    assert!(exists(&target.path));
}

#[test]
fn uninstall_refuses_a_path_outside_the_default_app_directories_and_the_home_itself() {
    let sb = sandbox();
    let outside = make_app(&sb.mkdir("outside"), "com.example.myapp", "MyApp");
    let mut opts = Options::new(&outside);
    opts.confirm = true;
    let report = uninstall(&sb.ctx, &opts);
    assert_eq!(code(&report), "not_allowed_dir");
    let mut home = Options::new(&sb.ctx.home);
    home.confirm = true;
    assert_eq!(code(&uninstall(&sb.ctx, &home)), "not_an_app");
    let mut system = Options::new("/System/Applications/Fake.app");
    system.confirm = true;
    assert_eq!(code(&uninstall(&sb.ctx, &system)), "system_app");
    assert!(exists(&outside));
}

#[test]
fn the_seam_can_only_narrow_the_scope() {
    let sb = sandbox();
    let tools = sb.mkdir_home("tools");
    let evil = make_app(&tools, "com.example.evil", "Evil");
    make_app(&sb.home_path("Applications"), "com.example.nice", "Nice");
    let seammed = list_apps(&sb.ctx.home, Some(&[tools.clone()]));
    assert!(seammed.is_empty());
    let defaults = inventory(&sb);
    assert!(defaults.iter().any(|a| a.bundle_id == "com.example.nice"));
    assert!(!defaults.iter().any(|a| a.bundle_id == "com.example.evil"));
    let mut opts = Options::new(&evil);
    opts.confirm = true;
    opts.app_dirs = Some(vec![tools.clone()]);
    let report = uninstall(&sb.ctx, &opts);
    assert_eq!(code(&report), "not_allowed_dir");
    for env in [&[("DUSTLESS_UI_TESTING", "1")][..], &[][..]] {
        let out = sb.cli_with(&["apps", "--uninstall", &evil, "--confirm", "--json"], env);
        assert_eq!(out.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&out.stdout).contains("app not found in inventory"));
    }
    assert!(exists(&format!("{evil}/Contents/Info.plist")));
}

#[test]
fn confirmed_uninstall_moves_the_app_and_related_paths_to_the_trash() {
    let sb = sandbox();
    for rel in ALL_LEFTOVERS {
        leftover(&sb.ctx.home, "com.example.myapp", rel);
    }
    let target = fixture(&sb, "com.example.myapp", "MyApp");
    let other = fixture(&sb, "com.example.other", "OtherApp");
    let report = uninstall(&sb.ctx, &request(&sb, &target, target.related_paths.clone()));
    assert_eq!(report.summary.trashed as usize, 1 + target.related_paths.len());
    assert_eq!(report.summary.failed, 0);
    assert_eq!(report.summary.skipped, 0);
    assert!(gone(&target.path));
    assert!(target.related_paths.iter().all(|path| gone(path)));
    assert!(fs::read_dir(sb.home_path(".Trash")).unwrap().count() >= 1 + target.related_paths.len());
    assert!(exists(&other.path));
    assert_eq!(report.outcomes[0].detail.as_ref().unwrap().code, "moved_to_trash");
}

#[test]
fn purge_deletes_permanently() {
    let sb = sandbox();
    leftover(&sb.ctx.home, "com.example.purge", "Application Support/{id}");
    let target = fixture(&sb, "com.example.purge", "PurgeApp");
    let mut opts = request(&sb, &target, target.related_paths.clone());
    opts.purge = true;
    let report = uninstall(&sb.ctx, &opts);
    assert_eq!(report.summary.purged as usize, 1 + target.related_paths.len());
    assert_eq!(report.summary.trashed, 0);
    assert!(gone(&target.path));
    assert!(target.related_paths.iter().all(|path| gone(path)));
    assert!(!exists(&sb.home_path(".Trash")));
}

#[test]
fn a_missing_related_path_is_skipped_and_an_unrelated_one_is_refused() {
    let sb = sandbox();
    leftover(&sb.ctx.home, "com.example.myapp", "Application Support/{id}");
    let target = fixture(&sb, "com.example.myapp", "MyApp");
    let ghost = sb.home_path("Library/Logs/com.example.myapp");
    let mut related = target.related_paths.clone();
    related.push(ghost);
    let report = uninstall(&sb.ctx, &request(&sb, &target, related));
    let skipped: Vec<_> = report.outcomes.iter().filter(|o| o.status == Status::Skipped).collect();
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0].detail.as_ref().unwrap().code, "not_found");

    let other = fixture(&sb, "com.example.other", "OtherApp");
    let target = fixture(&sb, "com.example.myapp", "MyApp");
    let report = uninstall(&sb.ctx, &request(&sb, &target, vec![other.path.clone()]));
    assert_eq!(code(&report), "not_a_leftover");
    assert!(exists(&other.path));
}

#[test]
fn a_partial_uninstall_reports_the_failed_item_and_keeps_it() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let sb = sandbox();
    let cache = leftover(&sb.ctx.home, "com.example.partial", "Caches/{id}");
    let target = fixture(&sb, "com.example.partial", "Partial");
    let parent = sb.home_path("Library/Caches");
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o500)).unwrap();
    let report = uninstall(&sb.ctx, &request(&sb, &target, target.related_paths.clone()));
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(report.summary.trashed >= 1);
    assert_eq!(report.summary.failed, 1);
    assert!(gone(&target.path));
    assert!(exists(&cache));
    let failed = report.outcomes.iter().find(|o| o.status == Status::Failed).unwrap();
    assert_eq!(failed.detail.as_ref().unwrap().code, "io_error");
}

#[test]
fn the_related_only_retry_moves_only_the_failed_item() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let sb = sandbox();
    let support = leftover(&sb.ctx.home, "com.example.retry", "Application Support/{id}");
    let cache = leftover(&sb.ctx.home, "com.example.retry", "Caches/{id}");
    let target = fixture(&sb, "com.example.retry", "Retry");
    let parent = sb.home_path("Library/Caches");
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o500)).unwrap();
    let first = uninstall(&sb.ctx, &request(&sb, &target, target.related_paths.clone()));
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(first.summary.trashed >= 2);
    assert_eq!(first.summary.failed, 1);
    assert!(gone(&target.path) && gone(&support) && exists(&cache));
    let mut retry = request(&sb, &target, vec![cache.clone()]);
    retry.bundle_id = Some(target.bundle_id.clone());
    let report = uninstall_related(&sb.ctx, &retry);
    assert_eq!(report.summary.trashed, 1);
    assert_eq!(report.summary.failed, 0);
    assert!(gone(&cache));
}

#[test]
fn the_retry_refuses_when_the_app_exists_again_or_the_path_is_not_a_leftover() {
    let sb = sandbox();
    let cache = leftover(&sb.ctx.home, "com.example.retry", "Caches/{id}");
    let target = fixture(&sb, "com.example.retry", "Retry");
    let mut retry = request(&sb, &target, vec![cache.clone()]);
    retry.bundle_id = Some("com.example.retry".to_string());
    let report = uninstall_related(&sb.ctx, &retry);
    assert_eq!(report.summary.failed, 1);
    assert_eq!(code(&report), "target_changed");
    assert!(exists(&target.path) && exists(&cache));

    fs::remove_dir_all(&target.path).unwrap();
    let canary = sb.write_home("Documents/personal.txt", 5);
    retry.related_paths = vec![canary.clone()];
    let report = uninstall_related(&sb.ctx, &retry);
    assert_eq!(code(&report), "not_a_leftover");
    assert!(exists(&canary));
}

#[test]
fn a_second_retry_skips_an_item_that_is_already_gone() {
    let sb = sandbox();
    let cache = leftover(&sb.ctx.home, "com.example.retry", "Caches/{id}");
    let target = fixture(&sb, "com.example.retry", "Retry");
    fs::remove_dir_all(&target.path).unwrap();
    let mut retry = request(&sb, &target, vec![cache]);
    retry.bundle_id = Some("com.example.retry".to_string());
    assert_eq!(uninstall_related(&sb.ctx, &retry).summary.trashed, 1);
    let second = uninstall_related(&sb.ctx, &retry);
    assert_eq!(second.summary.skipped, 1);
    assert_eq!(second.summary.trashed, 0);
}

#[test]
fn the_retry_validates_the_bundle_id_before_touching_anything() {
    let sb = sandbox();
    let target = fixture(&sb, "com.example.retry", "Retry");
    fs::remove_dir_all(&target.path).unwrap();
    for id in ["com.apple.thing", "../../victim", ""] {
        let mut retry = request(&sb, &target, vec![]);
        retry.bundle_id = Some(id.to_string());
        let expected = if id.starts_with("com.apple.") { "system_app" } else { "bad_bundle_id" };
        assert_eq!(code(&uninstall_related(&sb.ctx, &retry)), expected);
    }
    let mut unconfirmed = request(&sb, &target, vec![]);
    unconfirmed.bundle_id = Some("com.example.retry".to_string());
    unconfirmed.confirm = false;
    assert_eq!(code(&uninstall_related(&sb.ctx, &unconfirmed)), "confirm_required");
}

#[test]
fn a_bundle_id_changed_after_the_inventory_was_read_is_refused() {
    let sb = sandbox();
    let related = leftover(&sb.ctx.home, "com.example.changed", "Caches/{id}");
    let target = fixture(&sb, "com.example.changed", "Changed");
    fs::write(format!("{}/Contents/Info.plist", target.path), plist("com.apple.changed", "Changed", None)).unwrap();
    let report = uninstall(&sb.ctx, &request(&sb, &target, target.related_paths.clone()));
    assert_eq!(report.summary.failed, 1);
    assert_eq!(code(&report), "system_app");
    assert!(exists(&target.path) && exists(&related));
}

#[test]
fn an_app_moved_after_the_inventory_was_read_is_refused() {
    let sb = sandbox();
    let related = leftover(&sb.ctx.home, "com.example.moved", "Caches/{id}");
    let target = fixture(&sb, "com.example.moved", "Moved");
    let moved = sb.home_path("Moved.app");
    fs::rename(&target.path, &moved).unwrap();
    let report = uninstall(&sb.ctx, &request(&sb, &target, target.related_paths.clone()));
    assert_eq!(report.summary.failed, 1);
    assert_eq!(report.summary.trashed, 0);
    assert_eq!(code(&report), "no_bundle_id");
    assert!(exists(&moved) && exists(&related));
}

#[test]
fn a_crafted_bundle_identifier_cannot_aim_the_uninstall_outside_home() {
    let sb = sandbox();
    let victim = sb.mkdir("victim");
    fs::write(format!("{victim}/precious.txt"), "not yours").unwrap();
    let traversal = "../../../victim";
    let dir = sb.home_path("Applications");
    let evil = make_app(&dir, traversal, "Evil");
    let precious = || exists(&format!("{victim}/precious.txt"));

    let apps = inventory(&sb);
    assert!(find(&apps, traversal).related_paths.is_empty());

    let mut opts = Options::new(&evil);
    opts.confirm = true;
    opts.purge = true;
    opts.app_dirs = Some(vec![dir.clone()]);
    opts.related_paths = vec![victim.clone(), format!("{}/Library/Caches/{traversal}", sb.ctx.home)];
    let report = uninstall(&sb.ctx, &opts);
    assert_eq!((report.summary.purged, report.summary.trashed, report.summary.failed), (0, 0, 1));
    assert_eq!(code(&report), "bad_bundle_id");
    assert!(precious() && exists(&evil));

    opts.purge = false;
    opts.related_paths = vec![];
    let report = uninstall(&sb.ctx, &opts);
    assert_eq!((report.summary.purged, report.summary.trashed), (0, 0));

    for id in ["com/example", "com\\example", "..", "a/../../b"] {
        let app = make_app(&dir, id, "Slashy");
        opts.app_path = app.clone();
        opts.purge = true;
        let report = uninstall(&sb.ctx, &opts);
        assert_eq!((report.summary.purged, report.summary.trashed), (0, 0), "{id}");
        assert!(exists(&app));
    }
    assert!(precious());
}

#[test]
fn dot_and_control_character_ids_cannot_collapse_onto_library_directories() {
    let sb = sandbox();
    sb.write_home("Library/Caches/precious.txt", 5);
    let dir = sb.home_path("Applications");
    for (id, name) in [(".", "Dot"), ("com.example\u{0}evil", "Nul")] {
        let app = make_app(&dir, id, name);
        let mut opts = Options::new(&app);
        opts.confirm = true;
        opts.purge = true;
        opts.app_dirs = Some(vec![dir.clone()]);
        opts.related_paths = vec![sb.home_path("Library/Caches")];
        let report = uninstall(&sb.ctx, &opts);
        assert_eq!((report.summary.purged, report.summary.trashed), (0, 0));
        assert_eq!(code(&report), "bad_bundle_id");
        assert!(exists(&sb.home_path("Library/Caches/precious.txt")) && exists(&app));
    }
}

#[test]
fn a_leftover_that_resolves_outside_home_is_refused_on_its_own() {
    let sb = sandbox();
    let victim = sb.mkdir("victim");
    let good = fixture(&sb, "com.example.good", "Good");
    let report = uninstall(&sb.ctx, &request(&sb, &good, vec![victim.clone()]));
    assert_eq!((report.summary.trashed, report.summary.failed), (0, 1));
    assert_eq!(code(&report), "leftover_escapes_home");
    assert!(exists(&victim) && exists(&good.path));
}

#[test]
fn trash_names_never_collide_and_never_overwrite() {
    let sb = sandbox();
    let trash = sb.mkdir_home(".Trash");
    fs::write(format!("{trash}/Cache"), "old").unwrap();
    fs::write(format!("{trash}/Cache.1"), "older").unwrap();
    let mut names = Vec::new();
    for round in 0..3 {
        let item = sb.write_home(&format!("round{round}/Cache"), 10 + round);
        let moved = dustless::uninstall::move_to_trash(&sb.ctx, &item, &trash, None);
        assert_eq!(moved.status, Status::Trashed);
        names.push(moved.detail.unwrap().params.unwrap()["path"].clone());
    }
    assert_eq!(names, [format!("{trash}/Cache.2"), format!("{trash}/Cache.3"), format!("{trash}/Cache.4")]);
    assert_eq!(fs::read_to_string(format!("{trash}/Cache")).unwrap(), "old");
    assert_eq!(fs::read_to_string(format!("{trash}/Cache.1")).unwrap(), "older");
}

#[test]
fn concurrent_moves_of_the_same_name_each_get_their_own_trash_entry() {
    let sb = sandbox();
    let trash = sb.mkdir_home(".Trash");
    let items: Vec<String> = (0..24).map(|n| sb.write_home(&format!("src{n}/Same.bin"), 100 + n)).collect();
    let results: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = items.iter().map(|item| scope.spawn(|| dustless::uninstall::move_to_trash(&sb.ctx, item, &trash, None))).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(results.iter().all(|r| r.status == Status::Trashed));
    let mut sizes: Vec<u64> = fs::read_dir(&trash).unwrap().flatten().map(|e| e.metadata().unwrap().len()).collect();
    sizes.sort();
    assert_eq!(sizes, (0..24).map(|n| 100 + n).collect::<Vec<u64>>());
    assert!(items.iter().all(|item| gone(item)));
}

#[test]
fn an_exclusive_rename_refuses_an_existing_destination() {
    let sb = sandbox();
    let from = sb.write("a", 3);
    let to = sb.write("b", 4);
    let err = dustless::uninstall::rename_excl(&from, &to).unwrap_err();
    assert_eq!(err.raw_os_error(), Some(libc::EEXIST));
    assert_eq!(fs::metadata(&to).unwrap().len(), 4);
    assert!(exists(&from));
}

#[test]
fn a_trash_on_another_volume_fails_with_a_structured_exdev_error_and_moves_nothing() {
    let sb = sandbox();
    let image = sb.path("tiny.dmg");
    let mount = sb.mkdir("mnt");
    let made = std::process::Command::new("hdiutil")
        .args(["create", "-size", "4m", "-fs", "APFS", "-volname", "dltrash", "-quiet", &image])
        .status();
    let attached = std::process::Command::new("hdiutil").args(["attach", "-quiet", "-nobrowse", "-mountpoint", &mount, &format!("{image}")]).status();
    let (Ok(made), Ok(attached)) = (made, attached) else { return };
    if !made.success() || !attached.success() {
        return;
    }
    let item = sb.write_home("Downloads/big.bin", 50);
    let moved = dustless::uninstall::move_to_trash(&sb.ctx, &item, &format!("{mount}/trash"), None);
    let _ = std::process::Command::new("hdiutil").args(["detach", "-force", "-quiet", &mount]).status();
    assert_eq!(moved.status, Status::Failed);
    let detail = moved.detail.unwrap();
    assert_eq!(detail.code, "io_error");
    assert_eq!(detail.params.unwrap()["code"], "EXDEV");
    assert!(exists(&item));
}

#[test]
fn the_cli_uninstall_refuses_a_missing_related_file_value_and_reports_a_json_error() {
    let sb = sandbox();
    let out = sb.cli(&["apps", "--uninstall-related", "com.example.x", "--app", "/Applications/X.app", "--confirm", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(json(&out)["error"].as_str().unwrap().contains("--related-file"));
    let selection = sb.path("sel.json");
    fs::write(&selection, "{\"a\":1}").unwrap();
    let out = sb.cli(&["apps", "--uninstall-related", "com.example.x", "--app", "/Applications/X.app", "--related-file", &selection, "--confirm", "--json"]);
    assert!(json(&out)["error"].as_str().unwrap().contains("mảng JSON"));
}

#[test]
fn the_cli_uninstalls_with_a_related_file_and_with_bundle_only() {
    let sb = sandbox();
    let support = leftover(&sb.ctx.home, "com.example.cli", "Application Support/{id}");
    let cache = leftover(&sb.ctx.home, "com.example.cli", "Caches/{id}");
    let target = fixture(&sb, "com.example.cli", "Cli");
    let env = [("DUSTLESS_UI_TESTING", "1")];
    let selection = sb.path("sel.json");
    fs::write(&selection, serde_json::to_string(&[&cache]).unwrap()).unwrap();
    let out = sb.cli_with(&["apps", "--uninstall", &target.path, "--confirm", "--json", "--related-file", &selection], &env);
    assert_eq!(out.status.code(), Some(0));
    let body = json(&out);
    assert_eq!(body["summary"]["trashed"], 2);
    assert_eq!(body["outcomes"][0]["status"], "trashed");
    assert!(gone(&target.path) && gone(&cache) && exists(&support));

    let again = fixture(&sb, "com.example.cli", "Cli");
    let out = sb.cli_with(&["apps", "--uninstall", &again.path, "--confirm", "--json", "--bundle-only"], &env);
    let body = json(&out);
    assert_eq!(body["summary"]["trashed"], 1);
    assert!(exists(&support));
}
