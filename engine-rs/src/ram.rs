use crate::render::bytes_of;
use crate::types::ser_num;
use regex_lite::Regex;
use serde::Serialize;
use std::sync::LazyLock;
use std::time::Duration;

const KIB: f64 = 1024.0;
pub const MIN_RECLAIMABLE_BYTES: u64 = 50 * 1024 * 1024;
const CRITICAL: [&str; 4] = ["kernel_task", "launchd", "WindowServer", "loginwindow"];

#[derive(Clone, Debug)]
pub struct ExecResult {
    pub code: i32,
    pub out: String,
    pub err: String,
}

pub enum KillError {
    NoSuchProcess,
    Denied,
    Other(String),
}

pub struct RamDeps<'a> {
    pub exec: &'a dyn Fn(&str, &[&str]) -> ExecResult,
    pub kill: &'a dyn Fn(i64, &str) -> Result<(), KillError>,
    pub own_pid: i64,
    pub parent_pid: Option<i64>,
    pub settle: Duration,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInfo {
    pub total: u64,
    pub used: u64,
    pub available: u64,
    pub free: u64,
    pub compressed: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub pressure: String,
    pub pressure_percent: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProcessInfo {
    pub pid: i64,
    pub ppid: i64,
    pub name: String,
    pub command: String,
    #[serde(serialize_with = "ser_num")]
    pub cpu: f64,
    pub mem: u64,
    pub owner: String,
    pub root: bool,
    pub category: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct KillResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reclaimable: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reclaimed: Option<u64>,
}

pub struct KillOptions {
    pub confirm: bool,
    pub force: bool,
    pub sigkill: bool,
}

fn refusal(reason: &str) -> KillResult {
    KillResult { ok: false, reason: Some(reason.to_string()), ..KillResult::default() }
}

fn number(text: &str) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty() { 0.0 } else { trimmed.parse::<f64>().unwrap_or(0.0) }
}

fn page_size(text: &str) -> u64 {
    Regex::new(r"page size of (\d+)\s*bytes")
        .ok()
        .and_then(|re| re.captures(text).and_then(|c| c.get(1)).and_then(|m| m.as_str().parse().ok()))
        .unwrap_or(0)
}

struct VmStat {
    free: u64,
    active: u64,
    wired: u64,
    compressed: u64,
}

fn vm_line(line: &str) -> Option<(&str, u64)> {
    let colon = line.find(':')?;
    let key = line[..colon].trim();
    if key.is_empty() || !line[..colon].chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c.is_whitespace()) {
        return None;
    }
    let rest = line[colon + 1..].trim_start();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let tail = &rest[digits.len()..];
    if digits.is_empty() || !(tail.is_empty() || tail == ".") {
        return None;
    }
    Some((key, digits.parse().ok()?))
}

fn parse_vm_stat(text: &str, page: u64) -> VmStat {
    let mut out = VmStat { free: 0, active: 0, wired: 0, compressed: 0 };
    for line in text.split('\n') {
        let Some((key, pages)) = vm_line(line) else { continue };
        let value = pages * page;
        match key {
            "Pages free" => out.free = value,
            "Pages active" => out.active = value,
            "Pages wired down" => out.wired = value,
            "Pages occupied by compressor" => out.compressed = value,
            _ => {}
        }
    }
    out
}

fn size_of(value: f64, unit: Option<&str>) -> u64 {
    let multiplier = match unit {
        Some("K") => KIB,
        Some("M") => KIB * KIB,
        Some("G") => KIB * KIB * KIB,
        Some("T") => KIB * KIB * KIB * KIB,
        _ => 1.0,
    };
    (value * multiplier).round() as u64
}

fn parse_swap(text: &str) -> (u64, u64) {
    let Ok(re) = Regex::new(r"(?i)total\s*=\s*([\d.]+)([KMGT])?\s*.*?used\s*=\s*([\d.]+)([KMGT])?") else { return (0, 0) };
    let Some(found) = re.captures(text) else { return (0, 0) };
    let part = |index: usize| found.get(index).map(|m| m.as_str());
    match (part(1), part(3)) {
        (Some(total), Some(used)) => (size_of(number(total), part(2)), size_of(number(used), part(4))),
        _ => (0, 0),
    }
}

pub fn memory_info(deps: &RamDeps) -> MemoryInfo {
    let total_out = (deps.exec)("sysctl", &["-n", "hw.memsize"]);
    let vm_out = (deps.exec)("vm_stat", &[]);
    let pressure_out = (deps.exec)("sysctl", &["-n", "vm.memory_pressure"]);
    let swap_out = (deps.exec)("sysctl", &["vm.swapusage"]);
    let total = number(&total_out.out) as u64;
    let page = match page_size(&vm_out.out) {
        0 => 16384,
        other => other,
    };
    let vm = parse_vm_stat(&vm_out.out, page);
    let used = vm.active + vm.wired + vm.compressed;
    let pressure_raw = number(&pressure_out.out);
    let pressure = if pressure_raw == 0.0 {
        "normal"
    } else if pressure_raw == 1.0 {
        "warn"
    } else {
        "critical"
    };
    let (swap_total, swap_used) = parse_swap(&swap_out.out);
    MemoryInfo {
        total,
        used,
        available: total.saturating_sub(used),
        free: vm.free,
        compressed: vm.compressed,
        swap_total,
        swap_used,
        pressure: pressure.to_string(),
        pressure_percent: if total > 0 { (used as f64 / total as f64 * 100.0).round() as u64 } else { 0 },
    }
}

fn marker_split(command: &str) -> Option<&str> {
    let mut best: Option<(usize, &str)> = None;
    for prefix in [".app/Contents/MacOS/", ".app/Contents/Resources/"] {
        if let Some(at) = command.rfind(prefix) {
            if best.map(|(seen, _)| at > seen).unwrap_or(true) {
                best = Some((at, prefix));
            }
        }
    }
    let (at, prefix) = best?;
    let after = &command[at + prefix.len()..];
    let bytes = after.as_bytes();
    let args = (0..bytes.len().saturating_sub(1)).find(|&i| (bytes[i] == b' ' || bytes[i] == b'\t') && bytes[i + 1] == b'-');
    Some(after[..args.unwrap_or(after.len())].trim_end())
}

fn executable_of(command: &str) -> String {
    if let Some(found) = marker_split(command) {
        return found.to_string();
    }
    if let Some(args) = command.find(" --") {
        return command[..args].to_string();
    }
    let head_end = command.find(char::is_whitespace);
    let head = &command[..head_end.unwrap_or(command.len())];
    if !head.starts_with('/') {
        return head.to_string();
    }
    let mut at = head_end;
    while let Some(start) = at.filter(|&position| position < command.len()) {
        let mut begin = start;
        while let Some(c) = command[begin..].chars().next().filter(|c| c.is_whitespace()) {
            begin += c.len_utf8();
        }
        let mut end = begin;
        while let Some(c) = command[end..].chars().next().filter(|c| !c.is_whitespace()) {
            end += c.len_utf8();
        }
        if !command[begin..end].contains('/') {
            return command[..begin].trim_end().to_string();
        }
        at = Some(end);
    }
    command.to_string()
}

static BROWSER: LazyLock<Regex> = LazyLock::new(|| Regex::new("(chrome|firefox|safari|brave|arc|edge|opera|vivaldi|orion|chromium)").expect("compiles"));
static EDITOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("(^|[^a-z])(code|cursor|zed|intellij|idea|pycharm|webstorm|vscode|sublime|atom|vim|neovim|nvim|emacs)").expect("compiles")
});
static CONTAINER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("(docker|containerd|colima|podman|qemu|hyperkit|virtualbox|vmware|utm)").expect("compiles"));
static LSP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("(language-server|tsserver|eslint|prettier|clangd|rust-analyzer|gopls|pylsp|jedi|solargraph)").expect("compiles"));

fn classify(command: &str) -> &'static str {
    let lower = command.to_lowercase();
    if BROWSER.is_match(&lower) {
        "browser"
    } else if EDITOR.is_match(&lower) {
        "editor"
    } else if CONTAINER.is_match(&lower) {
        "container"
    } else if LSP.is_match(&lower) {
        "lsp"
    } else {
        "other"
    }
}

fn parse_ps_line(line: &str) -> Option<ProcessInfo> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 6 {
        return None;
    }
    let pid = parts[0].parse::<i64>().ok().filter(|pid| *pid > 0)?;
    let command = parts[5..].join(" ");
    let executable = executable_of(&command);
    let name = executable.rsplit('/').next().unwrap_or(&executable).to_string();
    let owner = parts[2].to_string();
    Some(ProcessInfo {
        pid,
        ppid: parts[1].parse().unwrap_or(0),
        name,
        category: classify(&command).to_string(),
        command,
        cpu: number(parts[3]),
        mem: (number(parts[4]) * KIB) as u64,
        root: owner == "root",
        owner,
    })
}

pub fn processes(deps: &RamDeps) -> Vec<ProcessInfo> {
    let run = (deps.exec)("ps", &["-ax", "-o", "pid,ppid,ruser,pcpu,rss,command"]);
    let mut list: Vec<ProcessInfo> = run.out.split('\n').skip(1).filter_map(parse_ps_line).collect();
    list.sort_by(|a, b| b.mem.cmp(&a.mem));
    list
}

pub fn sort_processes(mut list: Vec<ProcessInfo>, key: &str) -> Vec<ProcessInfo> {
    match key {
        "name" => list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| b.name.cmp(&a.name))),
        "pid" => list.sort_by_key(|p| p.pid),
        "cpu" => list.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal)),
        _ => list.sort_by(|a, b| b.mem.cmp(&a.mem)),
    }
    list
}

pub fn kill_process(pid: i64, options: &KillOptions, deps: &RamDeps) -> KillResult {
    if pid <= 0 {
        return refusal("invalid PID");
    }
    if pid == 1 {
        return refusal("refusing to kill PID 1");
    }
    if pid == deps.own_pid {
        return refusal("refusing to kill the current process");
    }
    if Some(pid) == deps.parent_pid {
        return refusal("refusing to kill the parent shell");
    }
    let list = processes(deps);
    let Some(target) = list.iter().find(|p| p.pid == pid) else { return refusal("process not found") };
    if CRITICAL.contains(&target.name.as_str()) {
        return refusal(&format!("refusing critical process {}", target.name));
    }
    if target.root && !options.force {
        return refusal("refusing root-owned process (use --force to override)");
    }
    if target.name.to_lowercase().contains("dustless") || target.command.to_lowercase().contains("dustless") {
        return refusal("refusing to kill Dustless");
    }
    if target.mem < MIN_RECLAIMABLE_BYTES {
        return refusal(&format!(
            "memory {} is below {} threshold; killing it would not help",
            bytes_of(target.mem),
            bytes_of(MIN_RECLAIMABLE_BYTES)
        ));
    }
    if !options.confirm {
        return KillResult { reclaimable: Some(target.mem), ..refusal("dry-run: add --confirm to signal") };
    }
    let before = memory_info(deps);
    let signal = if options.sigkill { "SIGKILL" } else { "SIGTERM" };
    match (deps.kill)(pid, signal) {
        Ok(()) => {}
        Err(KillError::NoSuchProcess) => return refusal("process not found"),
        Err(KillError::Denied) => return refusal("permission denied"),
        Err(KillError::Other(message)) => return refusal(&format!("could not signal process: {message}")),
    }
    std::thread::sleep(deps.settle);
    let after = memory_info(deps);
    KillResult {
        ok: true,
        reason: None,
        reclaimable: Some(target.mem),
        reclaimed: Some(after.available.saturating_sub(before.available)),
    }
}

#[cfg(unix)]
pub fn system_kill(pid: i64, signal: &str) -> Result<(), KillError> {
    let code = if signal == "SIGKILL" { libc::SIGKILL } else { libc::SIGTERM };
    if unsafe { libc::kill(pid as libc::pid_t, code) } == 0 {
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    match err.raw_os_error() {
        Some(errno) if errno == libc::ESRCH => Err(KillError::NoSuchProcess),
        Some(errno) if errno == libc::EPERM || errno == libc::EACCES => Err(KillError::Denied),
        _ => Err(KillError::Other(err.to_string())),
    }
}

#[cfg(not(unix))]
pub fn system_kill(_pid: i64, _signal: &str) -> Result<(), KillError> {
    Err(KillError::Other("signals are not supported on this platform".to_string()))
}
