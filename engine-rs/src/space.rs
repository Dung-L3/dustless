use crate::types::{Finding, ScanReport, Tier};
use crate::util::{disk_bytes, exec, mtime_ms};
use crate::walk::walk_dir;
use std::collections::HashSet;
use std::fs;

pub struct TreeUsage {
    pub bytes: u64,
    pub mtime: f64,
}

pub struct MeasuredPath {
    pub path: String,
    pub bytes: u64,
}

#[cfg(unix)]
fn statfs_bytes(path: &str) -> Option<u64> {
    let c_path = std::ffi::CString::new(path).ok()?;
    let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
    let status = unsafe { libc::statfs(c_path.as_ptr(), &mut stat) };
    if status != 0 {
        return None;
    }
    let block = stat.f_bsize as u64;
    let available = stat.f_bavail as u64;
    if block == 0 || available == 0 { None } else { Some(block * available) }
}

#[cfg(not(unix))]
fn statfs_bytes(_path: &str) -> Option<u64> {
    None
}

#[cfg(unix)]
pub fn total_bytes(path: &str) -> Option<u64> {
    let c_path = std::ffi::CString::new(path).ok()?;
    let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c_path.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    Some(stat.f_bsize as u64 * stat.f_blocks as u64)
}

#[cfg(not(unix))]
pub fn total_bytes(_path: &str) -> Option<u64> {
    None
}

pub fn free_space(path: &str) -> u64 {
    statfs_bytes(path).unwrap_or_else(|| df_bytes(path))
}

fn df_bytes(path: &str) -> u64 {
    let run = exec("df", &["-k", path]);
    let last = run.out.trim().lines().last().unwrap_or("").to_string();
    last.split_whitespace()
        .nth(3)
        .and_then(|field| field.parse::<u64>().ok())
        .map(|kb| kb * 1024)
        .unwrap_or(0)
}

pub fn tree_usage(path: &str) -> Option<TreeUsage> {
    let root = fs::symlink_metadata(path).ok()?;
    let mtime = mtime_ms(&root);
    if root.is_dir() {
        let tree = walk_dir(path, mtime, 0.0);
        return Some(TreeUsage { bytes: tree.bytes, mtime: tree.mtime });
    }
    Some(TreeUsage { bytes: if root.is_file() { disk_bytes(&root) } else { 0 }, mtime })
}

fn comparable(path: &str) -> String {
    let mut out = String::new();
    let mut last = false;
    for ch in path.chars() {
        if ch == '/' || ch == '\\' {
            if !last {
                out.push('/');
            }
            last = true;
        } else {
            out.push(ch);
            last = false;
        }
    }
    if out.ends_with('/') {
        out.pop();
    }
    out
}

pub fn is_nested(child: &str, parent: &str) -> bool {
    let inner = comparable(child);
    let outer = comparable(parent);
    inner == outer || inner.starts_with(&format!("{outer}/"))
}

pub fn accounted_bytes(entries: &[MeasuredPath]) -> u64 {
    let mut ordered: Vec<&MeasuredPath> = entries.iter().collect();
    ordered.sort_by_key(|entry| entry.path.encode_utf16().count());
    let mut parents: Vec<&str> = Vec::new();
    let mut total = 0;
    for entry in ordered {
        if parents.iter().any(|parent| is_nested(&entry.path, parent)) {
            continue;
        }
        parents.push(&entry.path);
        total += entry.bytes;
    }
    total
}

pub fn adjust_scan_accounting(mut report: ScanReport) -> ScanReport {
    let mut countable: Vec<&Finding> = report
        .findings
        .iter()
        .filter(|finding| !finding.blocked && matches!(finding.tier, Tier::Green | Tier::Yellow))
        .collect();
    countable.sort_by_key(|finding| finding.path.encode_utf16().count());
    let mut claimed: Vec<&str> = Vec::new();
    let mut counted: HashSet<&str> = HashSet::new();
    for finding in countable {
        if claimed.iter().any(|parent| is_nested(&finding.path, parent)) {
            continue;
        }
        claimed.push(&finding.path);
        counted.insert(&finding.path);
    }
    let mut totals = report.totals;
    for tier in [Tier::Green, Tier::Yellow] {
        let bytes = report
            .findings
            .iter()
            .filter(|finding| finding.tier == tier && !finding.blocked && counted.contains(finding.path.as_str()))
            .map(|finding| finding.bytes)
            .sum();
        let bucket = if tier == Tier::Green { &mut totals.green } else { &mut totals.yellow };
        bucket.bytes = bytes;
    }
    report.reclaimable = totals.green.bytes + totals.yellow.bytes;
    report.totals = totals;
    report
}
