#![cfg(target_os = "macos")]
mod common;
use common::*;
use std::fs;
use std::time::{Duration, UNIX_EPOCH};

// KiB, not MiB: largefiles measures allocated blocks, so the fixture is written for real; multiples of
// 4 KiB keep the allocated size equal to the length. The 200 MiB default is checked on its own.
const KIB: u64 = 1024;
const FILM: u64 = 300 * KIB;
const BACKUP: u64 = 260 * KIB;
const NOTES: u64 = 150 * KIB;
const OVER: [&str; 2] = ["--min-size", "200KiB"];
const PINNED_SECS: u64 = 1_680_674_828;

fn plant(path: &str, bytes: u64) -> String {
    fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
    fs::write(path, vec![0u8; bytes as usize]).unwrap();
    path.to_string()
}

fn stage(sb: &Sandbox, link: bool) {
    let film = plant(&sb.home_path("Downloads/film.mov"), FILM);
    fs::File::options().write(true).open(&film).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(PINNED_SECS)).unwrap();
    plant(&sb.home_path("Downloads/backup.tar"), BACKUP);
    plant(&sb.home_path("Documents/notes.bin"), NOTES);
    plant(&sb.home_path("Documents/tiny.txt"), 1024);
    plant(&sb.home_path(".Trash/already-deleted.bin"), 400 * KIB);
    plant(&sb.home_path("project/.git/objects/pack-0001"), 500 * KIB);
    if link {
        std::os::unix::fs::symlink(&film, sb.home_path("Downloads/film-link.mov")).unwrap();
    }
}

fn listed(sb: &Sandbox, extra: &[&str]) -> Vec<serde_json::Value> {
    let mut args = vec!["largefiles", "--json"];
    args.extend_from_slice(extra);
    let out = sb.cli(&args);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    json(&out).as_array().unwrap().clone()
}

fn names(files: &[serde_json::Value]) -> Vec<String> {
    files.iter().map(|f| f["path"].as_str().unwrap().rsplit('/').next().unwrap().to_string()).collect()
}

fn delete(sb: &Sandbox, args: &[&str]) -> (Option<i32>, serde_json::Value) {
    let mut full = vec!["largefiles", "--delete"];
    full.extend_from_slice(args);
    let out = sb.cli(&full);
    (out.status.code(), json(&out))
}

fn detail_code(report: &serde_json::Value) -> String {
    report["outcomes"][0]["detail"]["code"].as_str().unwrap_or("").to_string()
}

#[test]
fn listing_shows_only_files_over_the_threshold_largest_first() {
    let sb = sandbox();
    stage(&sb, true);
    assert_eq!(dustless::largefiles::DEFAULT_MIN_SIZE, 200 * 1024 * 1024);
    assert!(listed(&sb, &[]).is_empty());
    let files = listed(&sb, &OVER);
    assert_eq!(names(&files), ["film.mov", "backup.tar"]);
    assert_eq!(files.iter().map(|f| f["size"].as_u64().unwrap()).collect::<Vec<_>>(), [FILM, BACKUP]);
    assert!((files[0]["mtime"].as_f64().unwrap() - PINNED_SECS as f64 * 1000.0).abs() < 1000.0);
}

#[test]
fn listing_skips_the_trash_git_internals_and_symlinks() {
    let sb = sandbox();
    stage(&sb, true);
    let files = listed(&sb, &["--min-size", "1b"]);
    let paths: Vec<&str> = files.iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert!(!paths.iter().any(|p| p.ends_with(".Trash/already-deleted.bin") || p.ends_with(".git/objects/pack-0001")));
    let found = names(&files);
    assert!(found.contains(&"notes.bin".to_string()) && found.contains(&"tiny.txt".to_string()));
    assert!(!found.contains(&"film-link.mov".to_string()));
    assert_eq!(found.iter().filter(|n| *n == "film.mov").count(), 1);
}

#[test]
fn min_size_takes_units_or_a_plain_byte_count_and_limit_keeps_the_biggest() {
    let sb = sandbox();
    stage(&sb, false);
    assert_eq!(names(&listed(&sb, &["--min-size", "100kb"])), ["film.mov", "backup.tar", "notes.bin"]);
    assert_eq!(names(&listed(&sb, &["--min-size", "300KiB"])), ["film.mov"]);
    assert_eq!(names(&listed(&sb, &["--min-size", &FILM.to_string()])), ["film.mov"]);
    assert_eq!(names(&listed(&sb, &["--min-size", "100kb", "--limit", "2"])), ["film.mov", "backup.tar"]);
}

#[test]
fn an_invalid_min_size_is_rejected_without_walking() {
    let sb = sandbox();
    let out = sb.cli(&["largefiles", "--json", "--min-size", "twenty"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out), serde_json::json!({ "error": "invalid --min-size", "value": "twenty" }));
}

#[test]
fn the_human_listing_names_the_file_its_size_and_its_path() {
    let sb = sandbox();
    stage(&sb, false);
    let out = sb.cli(&["largefiles", OVER[0], OVER[1]]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0));
    assert!(text.contains("film.mov") && text.contains("300.0 KB") && text.contains("2023-04-05"));
    assert!(text.contains(&sb.home_path("Downloads/film.mov")));
}

#[test]
fn delete_refuses_without_confirm_and_leaves_the_file() {
    let sb = sandbox();
    stage(&sb, false);
    let film = sb.home_path("Downloads/film.mov");
    let (code, report) = delete(&sb, &[&film, "--json"]);
    assert_eq!(code, Some(1));
    assert_eq!(detail_code(&report), "confirm_required");
    assert!(exists(&film));
}

#[test]
fn delete_moves_the_file_to_the_trash_instead_of_unlinking_it() {
    let sb = sandbox();
    stage(&sb, false);
    let film = sb.home_path("Downloads/film.mov");
    let (code, report) = delete(&sb, &[&film, "--confirm", "--json"]);
    assert_eq!(code, Some(0));
    assert_eq!(report["summary"]["trashed"], 1);
    assert_eq!(report["summary"]["totalBytes"], FILM);
    assert_eq!(report["outcomes"][0]["status"], "trashed");
    assert!(!exists(&film));
    assert_eq!(fs::metadata(sb.home_path(".Trash/film.mov")).unwrap().len(), FILM);
}

#[test]
fn delete_refuses_a_path_outside_the_scanned_roots() {
    let sb = sandbox();
    stage(&sb, false);
    let victim = plant(&sb.path("outside/keepme.bin"), FILM);
    let (code, report) = delete(&sb, &[&victim, "--confirm", "--json"]);
    assert_eq!(code, Some(1));
    assert_eq!(detail_code(&report), "outside_roots");
    assert!(exists(&victim));
}

#[test]
fn delete_names_symlinks_protected_targets_and_symlinked_parents() {
    let sb = sandbox();
    stage(&sb, false);
    let target = sb.home_path("Downloads/backup.tar");
    let link = sb.home_path("Downloads/backup-link.tar");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let (code, report) = delete(&sb, &[&link, "--confirm", "--json"]);
    assert_eq!((code, detail_code(&report).as_str()), (Some(1), "symlink"));
    assert!(exists(&target));

    let home_link = sb.home_path("Downloads/home-link");
    std::os::unix::fs::symlink(&sb.ctx.home, &home_link).unwrap();
    let (_, report) = delete(&sb, &[&home_link, "--confirm", "--json"]);
    assert_eq!(detail_code(&report), "protected");
    assert!(exists(&sb.ctx.home));

    let alias = sb.home_path("downloads-alias");
    std::os::unix::fs::symlink(sb.home_path("Downloads"), &alias).unwrap();
    let (_, report) = delete(&sb, &[&format!("{alias}/backup.tar"), "--confirm", "--json"]);
    assert_eq!(detail_code(&report), "symlink");
    assert!(exists(&target));
}

#[test]
fn delete_refuses_directories_and_red_listed_paths() {
    let sb = sandbox();
    stage(&sb, false);
    let dir = sb.home_path("Downloads");
    let (code, report) = delete(&sb, &[&dir, "--confirm", "--json"]);
    assert_eq!((code, detail_code(&report).as_str()), (Some(1), "not_a_regular_file"));
    assert!(exists(&sb.home_path("Downloads/backup.tar")));

    let notes = sb.home_path("Documents/notes.bin");
    let (code, report) = delete(&sb, &[&notes, "--confirm", "--json"]);
    assert_eq!(code, Some(1));
    assert_eq!(report["outcomes"][0]["status"], "failed");
    assert_eq!(detail_code(&report), "red_list");
    assert_eq!(fs::metadata(&notes).unwrap().len(), NOTES);

    let pack = sb.home_path("project/.git/objects/pack-0001");
    let (_, report) = delete(&sb, &[&pack, "--confirm", "--json"]);
    assert_eq!(detail_code(&report), "red_list");
    assert!(exists(&pack));
}

#[test]
fn delete_skips_a_path_that_is_not_there() {
    let sb = sandbox();
    stage(&sb, false);
    let ghost = sb.home_path("Downloads/never-existed.mov");
    let (_, report) = delete(&sb, &[&ghost, "--confirm", "--json"]);
    assert_eq!(report["outcomes"][0]["status"], "skipped");
    assert_eq!(detail_code(&report), "not_found");
    assert_eq!(report["summary"]["skipped"], 1);
    assert_eq!(report["summary"]["failed"], 0);
}

#[test]
fn a_delete_flag_with_no_value_is_a_usage_error() {
    let sb = sandbox();
    stage(&sb, false);
    let before: Vec<_> = fs::read_dir(&sb.ctx.home).unwrap().flatten().map(|e| e.file_name()).collect();
    for args in [vec!["largefiles", "--delete", "--json"], vec!["largefiles", "--delete", "--confirm", "--json"]] {
        let out = sb.cli(&args);
        assert_eq!(out.status.code(), Some(1));
        assert!(json(&out)["error"].as_str().unwrap().contains("--delete"));
    }
    let after: Vec<_> = fs::read_dir(&sb.ctx.home).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(before.len(), after.len());
}

#[test]
fn a_trash_name_collision_gets_a_numbered_suffix() {
    let sb = sandbox();
    stage(&sb, false);
    plant(&sb.home_path(".Trash/film.mov"), 10);
    let film = sb.home_path("Downloads/film.mov");
    let (code, report) = delete(&sb, &[&film, "--confirm", "--json"]);
    assert_eq!(code, Some(0));
    assert_eq!(report["outcomes"][0]["detail"]["params"]["path"], sb.home_path(".Trash/film.mov.1"));
    assert_eq!(fs::metadata(sb.home_path(".Trash/film.mov")).unwrap().len(), 10);
}
