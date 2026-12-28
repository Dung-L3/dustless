mod common;
use common::*;
use dustless::walk::{Tree, default_list, std_list, walk_dir, walk_dir_with};
use std::ffi::CString;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

// The walker counts allocated blocks (DECISIONS 214), so expectations come from the files' own st_blocks.
fn on_disk(path: &str) -> u64 {
    fs::symlink_metadata(path).unwrap().blocks() * 512
}

fn both(root: &str) -> (Tree, Tree) {
    (walk_dir_with(root, 0.0, 0.0, std_list), walk_dir_with(root, 0.0, 0.0, default_list))
}

fn same(root: &str) -> Tree {
    let (old, new) = both(root);
    assert_eq!(old.bytes, new.bytes);
    assert_eq!(old.mtime, new.mtime);
    assert_eq!(old.atime, new.atime);
    let default = walk_dir(root, 0.0, 0.0);
    assert_eq!((default.bytes, default.mtime, default.atime), (new.bytes, new.mtime, new.atime));
    new
}

#[test]
fn matches_the_std_walker_on_a_plain_tree() {
    let sb = sandbox();
    let files = [sb.write("t/a/one", 100), sb.write("t/a/b/two", 2_000), sb.write("t/a/b/c/three", 7), sb.write("t/empty-file", 0)];
    sb.mkdir("t/empty-dir");
    let tree = same(&sb.path("t"));
    assert_eq!(tree.bytes, files.iter().map(|f| on_disk(f)).sum::<u64>());
    assert!(tree.mtime > 0.0 && tree.atime > 0.0);
}

#[test]
fn counts_a_hardlink_once_across_directories() {
    let sb = sandbox();
    let first = sb.write("t/x/orig", 500);
    sb.mkdir("t/y/z");
    fs::hard_link(&first, sb.path("t/y/z/alias")).unwrap();
    fs::hard_link(&first, sb.path("t/alias2")).unwrap();
    let solo = sb.write("t/solo", 11);
    let tree = same(&sb.path("t"));
    assert_eq!(tree.bytes, on_disk(&first) + on_disk(&solo));
}

#[test]
fn does_not_follow_or_count_symlinks() {
    let sb = sandbox();
    sb.write("outside/big", 9_000);
    let real = sb.write("t/real", 40);
    symlink(sb.path("outside"), sb.path("t/to-dir")).unwrap();
    symlink(sb.path("outside/big"), sb.path("t/to-file")).unwrap();
    symlink(sb.path("nowhere"), sb.path("t/dangling")).unwrap();
    let tree = same(&sb.path("t"));
    assert_eq!(tree.bytes, on_disk(&real));
}

#[test]
fn skips_special_files_and_unreadable_directories_like_the_std_walker() {
    let sb = sandbox();
    let open = sb.write("t/open/file", 60);
    sb.write("t/locked/hidden", 5_000);
    let fifo = CString::new(sb.path("t/pipe")).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let locked = sb.path("t/locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let tree = same(&sb.path("t"));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(tree.bytes, on_disk(&open));
}

#[test]
fn a_missing_root_walks_to_nothing() {
    let sb = sandbox();
    let tree = same(&sb.path("not-here"));
    assert_eq!(tree.bytes, 0);
}

#[test]
fn handles_unicode_names_and_directories_larger_than_one_buffer() {
    let sb = sandbox();
    let mut expected = 0u64;
    for index in 0..6_000u64 {
        expected += on_disk(&sb.write(&format!("t/wide/{index:05}-{}", "n".repeat(60)), (index % 7) as usize));
    }
    expected += on_disk(&sb.write("t/thư-mục/tệp-đẹp", 321));
    let tree = same(&sb.path("t"));
    assert_eq!(tree.bytes, expected);
}
