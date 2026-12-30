#![allow(dead_code)]
use dustless::types::*;
use dustless::util::Ctx;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub struct Sandbox {
    pub root: PathBuf,
    pub home: PathBuf,
    pub ctx: Ctx,
}

pub fn sandbox() -> Sandbox {
    let unique = format!(
        "dustless-rs-{}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst),
        SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0)
    );
    let root = std::env::temp_dir().join(&unique);
    let home = std::env::temp_dir().join(format!("{unique}-home"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&root).unwrap();
    let ctx = Ctx {
        home: home.to_string_lossy().into_owned(),
        xdg_config_home: Some(root.join("config").to_string_lossy().into_owned()),
    };
    Sandbox { root, home, ctx }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
        let _ = fs::remove_dir_all(&self.home);
    }
}

impl Sandbox {
    pub fn path(&self, rel: &str) -> String {
        self.root.join(rel).to_string_lossy().into_owned()
    }

    pub fn home_path(&self, rel: &str) -> String {
        format!("{}/{rel}", self.ctx.home)
    }

    pub fn write(&self, rel: &str, size: usize) -> String {
        let path = self.path(rel);
        fs::create_dir_all(PathBuf::from(&path).parent().unwrap()).unwrap();
        fs::write(&path, vec![b'x'; size]).unwrap();
        path
    }

    pub fn write_home(&self, rel: &str, size: usize) -> String {
        let path = self.home_path(rel);
        fs::create_dir_all(PathBuf::from(&path).parent().unwrap()).unwrap();
        fs::write(&path, vec![b'x'; size]).unwrap();
        path
    }

    pub fn mkdir_home(&self, rel: &str) -> String {
        let path = self.home_path(rel);
        fs::create_dir_all(&path).unwrap();
        path
    }

    pub fn mkdir(&self, rel: &str) -> String {
        let path = self.path(rel);
        fs::create_dir_all(&path).unwrap();
        path
    }

    pub fn rules(&self, yaml: &str) {
        let dir = self.root.join("config/dustless");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("rules.yaml"), yaml).unwrap();
    }

    pub fn rules_for(&self, id: &str, tier: &str, pattern: &str) {
        self.rules(&format!("- id: {id}\n  tier: {tier}\n  desc: x\n  paths: {{ all: {} }}\n", serde_json::to_string(pattern).unwrap()));
    }

    pub fn cli(&self, args: &[&str]) -> Output {
        self.cli_with(args, &[])
    }

    pub fn cli_with(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dustless"));
        command.args(args).env("HOME", &self.ctx.home).env("NO_COLOR", "1").stdin(std::process::Stdio::null());
        match &self.ctx.xdg_config_home {
            Some(xdg) => command.env("XDG_CONFIG_HOME", xdg),
            None => command.env_remove("XDG_CONFIG_HOME"),
        };
        for (key, value) in env {
            command.env(key, value);
        }
        command.output().unwrap()
    }
}

pub fn json(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|err| panic!("not json: {err}: {}", String::from_utf8_lossy(&output.stdout)))
}

pub fn stamp(path: &str, days_ago: f64) {
    let when = SystemTime::now() - Duration::from_secs_f64(days_ago * 86_400.0);
    let meta = fs::symlink_metadata(path).unwrap();
    if meta.is_dir() {
        for entry in fs::read_dir(path).unwrap().flatten() {
            stamp(&entry.path().to_string_lossy(), days_ago);
        }
    }
    if !meta.file_type().is_symlink() {
        fs::File::open(path).unwrap().set_modified(when).unwrap();
    }
}

pub fn exists(path: &str) -> bool {
    fs::symlink_metadata(path).is_ok()
}

pub fn finding(rule_id: &str, path: &str, tier: Tier, bytes: u64) -> Finding {
    Finding {
        rule_id: rule_id.to_string(),
        tier,
        desc: "x".to_string(),
        path: path.to_string(),
        bytes,
        mtime: 0.0,
        atime: 0.0,
        age_days: 999.0,
        verified: true,
        blocked: false,
        note: Vec::new(),
    }
}

pub fn report(findings: Vec<Finding>) -> ScanReport {
    ScanReport {
        schema_version: SCHEMA_VERSION,
        findings,
        totals: Totals::default(),
        reclaimable: 0,
        free_before: 0,
        platform: "mac".to_string(),
        scanned_ms: 0,
        unscannable: Vec::new(),
        unscannable_summary: UnscannableSummary::default(),
        ignored_count: 0,
    }
}

pub fn choices(rule: &str, tier: &str) -> Option<std::collections::HashMap<String, String>> {
    Some(std::collections::HashMap::from([(rule.to_string(), tier.to_string())]))
}

pub fn git(dir: &str, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}
