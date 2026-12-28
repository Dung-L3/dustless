use crate::util::{dirname, join, mtime_ms, resolve};
use std::fs;

const INSTALL_MARKERS: [&str; 2] = [".package-lock.json", ".modules.yaml"];

pub fn is_live_dependency_tree(dir: &str) -> bool {
    let manifest_path = join(&dirname(&resolve(dir)), "package.json");
    let installed = newest_install_marker(dir);
    match fs::metadata(&manifest_path) {
        Ok(meta) => installed.map(|at| at >= mtime_ms(&meta)).unwrap_or(true),
        Err(_) => false,
    }
}

fn newest_install_marker(dir: &str) -> Option<f64> {
    INSTALL_MARKERS
        .iter()
        .filter_map(|marker| fs::metadata(join(dir, marker)).ok())
        .map(|meta| mtime_ms(&meta))
        .fold(None, |newest, at| match newest {
            Some(current) if current >= at => Some(current),
            _ => Some(at),
        })
}
