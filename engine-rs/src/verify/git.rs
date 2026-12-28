use super::VerifyResult;
use crate::util::{dirname, exists, is_absolute, join, resolve};
use regex_lite::Regex;
use std::fs;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(5);
const IN_PROGRESS_MARKERS: [&str; 6] = ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "BISECT_LOG", "rebase-merge", "rebase-apply"];

pub fn find_repo_root(start: &str) -> Option<String> {
    let mut current = resolve(start);
    loop {
        if exists(&join(&current, ".git")) {
            return Some(current);
        }
        let parent = dirname(&current);
        if parent == current {
            return None;
        }
        current = parent;
    }
}

pub fn git_clean(target: &str) -> VerifyResult {
    let Some(root) = find_repo_root(target) else { return VerifyResult::pass() };
    if let Some(git_dir) = resolve_git_dir(&root) {
        for marker in IN_PROGRESS_MARKERS {
            if exists(&join(&git_dir, marker)) {
                return VerifyResult::fail_with("git_in_progress", &[("marker", marker.to_string())]);
            }
        }
    }
    let Some((_, status)) = git(&root, &["status", "--porcelain"]) else {
        return VerifyResult::fail("git_unverifiable");
    };
    if !status.trim().is_empty() {
        return VerifyResult::fail("git_dirty");
    }
    if let Some((_, unpushed)) = git(&root, &["log", "@{u}..HEAD", "--oneline"]) {
        if !unpushed.trim().is_empty() {
            return VerifyResult::fail("git_unpushed");
        }
    }
    VerifyResult::pass()
}

pub fn git_ignored(target: &str) -> VerifyResult {
    let Some(root) = find_repo_root(target) else { return VerifyResult::pass() };
    let resolved = resolve(target);
    match git_exit(&root, &["check-ignore", "-q", "--", &resolved]) {
        None => VerifyResult::fail("git_unverifiable_ignore"),
        Some(1) => VerifyResult::pass(),
        Some(0) => VerifyResult::fail("git_ignored"),
        Some(code) => VerifyResult::fail_with("git_unverifiable_ignore", &[("exit", code.to_string())]),
    }
}

fn run_git(cwd: &str, args: &[&str]) -> Option<(i32, String)> {
    let mut child = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = pipe.read_to_end(&mut buffer);
        buffer
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < TIMEOUT => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let output = reader.join().unwrap_or_default();
    status.map(|status| (status.code().unwrap_or(-1), String::from_utf8_lossy(&output).into_owned()))
}

fn git(cwd: &str, args: &[&str]) -> Option<(i32, String)> {
    run_git(cwd, args).filter(|(code, _)| *code == 0)
}

fn git_exit(cwd: &str, args: &[&str]) -> Option<i32> {
    run_git(cwd, args).map(|(code, _)| code)
}

fn resolve_git_dir(root: &str) -> Option<String> {
    let dot = join(root, ".git");
    let meta = fs::metadata(&dot).ok()?;
    if meta.is_dir() {
        return Some(dot);
    }
    let text = fs::read_to_string(&dot).ok()?;
    let pattern = Regex::new(r"(?m)^gitdir:\s*(.+)$").ok()?;
    let pointer = pattern.captures(&text)?.get(1)?.as_str().trim().to_string();
    Some(if is_absolute(&pointer) { resolve(&pointer) } else { resolve(&join(root, &pointer)) })
}
