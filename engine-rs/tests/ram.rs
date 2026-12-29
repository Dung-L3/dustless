use dustless::ram::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

const KIB: u64 = 1024;
const MIB: u64 = KIB * KIB;

struct Row {
    pid: i64,
    name: &'static str,
    mem: u64,
    command: &'static str,
    root: bool,
}

fn row(pid: i64, name: &'static str, mem: u64, command: &'static str) -> Row {
    Row { pid, name, mem, command, root: false }
}

fn ps(rows: &[Row]) -> HashMap<String, ExecResult> {
    let lines: Vec<String> = rows
        .iter()
        .map(|r| format!("{} 1000 {} 0.0 {} {} {}", r.pid, if r.root { "root" } else { "alice" }, r.mem / KIB, r.name, r.command))
        .collect();
    let body = format!("PID PPID RUSER %CPU RSS COMMAND\n{}", lines.join("\n"));
    HashMap::from([("ps -ax -o pid,ppid,ruser,pcpu,rss,command".to_string(), ExecResult { code: 0, out: body, err: String::new() })])
}

fn memory(total: u64, free: u64, active: u64, wired: u64, compressed: u64, pressure: u8, swap: &str) -> HashMap<String, ExecResult> {
    let res = |out: String| ExecResult { code: 0, out, err: String::new() };
    HashMap::from([
        ("sysctl -n hw.memsize".to_string(), res(format!("{total}\n"))),
        (
            "vm_stat ".to_string(),
            res(format!(
                "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free: {free}\nPages active: {active}\nPages wired down: {wired}\nPages occupied by compressor: {compressed}"
            )),
        ),
        ("sysctl -n vm.memory_pressure".to_string(), res(format!("{pressure}\n"))),
        ("sysctl vm.swapusage".to_string(), res(swap.to_string())),
    ])
}

const SWAP: &str = "vm.swapusage: total = 2048.00M  used = 512.00M  free = 1536.00M  (encrypted)\n";

struct Harness {
    responses: HashMap<String, ExecResult>,
    signals: RefCell<Vec<(i64, String)>>,
    failure: Option<fn() -> KillError>,
    own: i64,
    parent: Option<i64>,
}

impl Harness {
    fn new(responses: HashMap<String, ExecResult>) -> Harness {
        Harness { responses, signals: RefCell::new(Vec::new()), failure: None, own: 4242, parent: Some(4343) }
    }

    fn with_ps(rows: &[Row]) -> Harness {
        Harness::new(ps(rows))
    }

    fn exec(&self, cmd: &str, args: &[&str]) -> ExecResult {
        let key = format!("{cmd} {}", args.join(" "));
        self.responses.get(&key).cloned().unwrap_or(ExecResult { code: 0, out: String::new(), err: String::new() })
    }

    fn kill(&self, pid: i64, signal: &str) -> Result<(), KillError> {
        self.signals.borrow_mut().push((pid, signal.to_string()));
        match self.failure {
            Some(make) => Err(make()),
            None => Ok(()),
        }
    }

    fn deps<'a>(&'a self, exec: &'a dyn Fn(&str, &[&str]) -> ExecResult, kill: &'a dyn Fn(i64, &str) -> Result<(), KillError>) -> RamDeps<'a> {
        RamDeps { exec, kill, own_pid: self.own, parent_pid: self.parent, settle: Duration::from_millis(0) }
    }

    fn kill_with(&self, pid: i64, confirm: bool, force: bool, sigkill: bool) -> KillResult {
        let exec = |c: &str, a: &[&str]| self.exec(c, a);
        let kill = |p: i64, s: &str| self.kill(p, s);
        kill_process(pid, &KillOptions { confirm, force, sigkill }, &self.deps(&exec, &kill))
    }

    fn list(&self) -> Vec<ProcessInfo> {
        let exec = |c: &str, a: &[&str]| self.exec(c, a);
        let kill = |p: i64, s: &str| self.kill(p, s);
        processes(&self.deps(&exec, &kill))
    }

    fn mem(&self) -> MemoryInfo {
        let exec = |c: &str, a: &[&str]| self.exec(c, a);
        let kill = |p: i64, s: &str| self.kill(p, s);
        memory_info(&self.deps(&exec, &kill))
    }

    fn signals(&self) -> Vec<(i64, String)> {
        self.signals.borrow().clone()
    }
}

#[test]
fn memory_figures_are_internally_consistent() {
    let mem = Harness::new(memory(17179869184, 100000, 500000, 200000, 50000, 0, SWAP)).mem();
    assert_eq!(mem.total, 17179869184);
    assert!(mem.used > 0 && mem.available > 0);
    assert!(mem.used + mem.available <= mem.total + 1);
    assert!(mem.swap_total > 0);
    assert_eq!(mem.swap_total, 2048 * MIB);
    assert_eq!(mem.swap_used, 512 * MIB);
    assert_eq!(mem.pressure, "normal");
}

#[test]
fn pressure_is_reported_and_not_just_free_ram() {
    let mem = Harness::new(memory(17179869184, 100, 900000, 800000, 100000, 4, SWAP)).mem();
    assert_eq!(mem.pressure, "critical");
    assert!(mem.pressure_percent > 0);
    let warn = Harness::new(memory(17179869184, 100, 900000, 800000, 100000, 1, SWAP)).mem();
    assert_eq!(warn.pressure, "warn");
}

#[test]
fn swap_bytes_stay_integers_when_sysctl_reports_a_fraction() {
    let swap = "vm.swapusage: total = 1024.00M  used = 5.12M  free = 1018.88M  (encrypted)\n";
    let mem = Harness::new(memory(34359738368, 100000, 500000, 200000, 50000, 0, swap)).mem();
    assert_eq!(mem.swap_used, (5.12 * MIB as f64).round() as u64);
    let json = serde_json::to_value(&mem).unwrap();
    assert_eq!(json["swapUsed"].as_u64(), Some(mem.swap_used));
}

#[test]
fn a_helper_whose_app_path_contains_a_space_keeps_its_full_name() {
    let rows = [row(31337, "Brave Browser Helper", 400 * MIB, "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser Helper --type=renderer")];
    assert_eq!(Harness::with_ps(&rows).list()[0].name, "Brave Browser Helper");
}

#[test]
fn processes_are_sorted_by_memory_and_categorised() {
    let rows = [
        row(1234, "Google Chrome Helper", 400 * MIB, "/Applications/Google Chrome.app/..."),
        row(5678, "Cursor", 800 * MIB, "/Applications/Cursor.app/..."),
        row(9999, "kernel_task", 5 * MIB, "kernel_task"),
    ];
    let list = Harness::with_ps(&rows).list();
    assert_eq!(list.iter().map(|p| p.pid).collect::<Vec<_>>(), vec![5678, 1234, 9999]);
    let category = |pid: i64| list.iter().find(|p| p.pid == pid).unwrap().category.clone();
    assert_eq!(category(1234), "browser");
    assert_eq!(category(5678), "editor");
    assert_eq!(category(9999), "other");
}

#[test]
fn kill_without_confirm_signals_nothing() {
    let harness = Harness::with_ps(&[row(1234, "Chrome", 400 * MIB, "/Chrome")]);
    let result = harness.kill_with(1234, false, false, false);
    assert!(!result.ok);
    assert!(result.reason.unwrap().to_lowercase().contains("dry-run"));
    assert_eq!(result.reclaimable, Some(400 * MIB));
    assert!(harness.signals().is_empty());
}

#[test]
fn kill_refuses_pid_one_root_critical_own_parent_and_tiny_processes() {
    let rows = [
        row(1, "launchd", 10 * 1024 * MIB, "/sbin/launchd"),
        Row { pid: 4321, name: "Docker", mem: 500 * MIB, command: "/Docker", root: true },
        row(777, "WindowServer", 500 * MIB, "/System/WindowServer"),
        row(42, "dustless", 500 * MIB, "bun dustless"),
        row(7, "zsh", 500 * MIB, "/bin/zsh"),
        row(1235, "Tiny", 10 * MIB, "/Tiny"),
    ];
    let mut harness = Harness::with_ps(&rows);
    harness.own = 42;
    harness.parent = Some(7);
    let reason = |pid: i64| harness.kill_with(pid, true, false, false).reason.unwrap_or_default();
    assert!(reason(1).contains("PID 1"));
    assert!(reason(4321).contains("root"));
    assert!(reason(777).contains("WindowServer"));
    assert!(reason(42).contains("current process"));
    assert!(reason(7).contains("parent shell"));
    assert!(reason(1235).contains("threshold"));
    assert!(reason(0).contains("invalid PID"));
    assert!(reason(55555).contains("process not found"));
    assert!(harness.signals().is_empty());
    let mut other = Harness::with_ps(&[row(42, "dustless", 500 * MIB, "bun dustless")]);
    other.own = 1;
    assert!(other.kill_with(42, true, false, false).reason.unwrap().contains("Dustless"));
    assert!(other.signals().is_empty());
}

#[test]
fn root_owned_processes_need_force_but_are_still_protected_by_name() {
    let rows = [Row { pid: 4321, name: "Docker", mem: 500 * MIB, command: "/Docker", root: true }];
    let harness = Harness::with_ps(&rows);
    assert!(harness.kill_with(4321, true, true, false).ok);
    assert_eq!(harness.signals(), vec![(4321, "SIGTERM".to_string())]);
}

#[test]
fn sigkill_needs_its_own_flag() {
    let harness = Harness::with_ps(&[row(1234, "Chrome", 400 * MIB, "/Chrome")]);
    harness.kill_with(1234, true, false, false);
    assert_eq!(harness.signals(), vec![(1234, "SIGTERM".to_string())]);
    let again = Harness::with_ps(&[row(1234, "Chrome", 400 * MIB, "/Chrome")]);
    again.kill_with(1234, true, false, true);
    assert_eq!(again.signals(), vec![(1234, "SIGKILL".to_string())]);
}

#[test]
fn a_vanished_or_protected_process_is_a_structured_refusal() {
    let mut vanished = Harness::with_ps(&[row(1234, "Chrome", 400 * MIB, "/Chrome")]);
    vanished.failure = Some(|| KillError::NoSuchProcess);
    assert_eq!(vanished.kill_with(1234, true, false, false).reason.as_deref(), Some("process not found"));
    let mut denied = Harness::with_ps(&[row(1234, "Chrome", 400 * MIB, "/Chrome")]);
    denied.failure = Some(|| KillError::Denied);
    let result = denied.kill_with(1234, true, false, true);
    assert!(!result.ok);
    assert_eq!(result.reason.as_deref(), Some("permission denied"));
    let mut other = Harness::with_ps(&[row(1234, "Chrome", 400 * MIB, "/Chrome")]);
    other.failure = Some(|| KillError::Other("boom".to_string()));
    assert_eq!(other.kill_with(1234, true, false, false).reason.as_deref(), Some("could not signal process: boom"));
}

#[test]
fn a_successful_kill_reports_the_measured_change() {
    let mut responses = ps(&[row(1234, "Chrome", 400 * MIB, "/Chrome")]);
    responses.extend(memory(17179869184, 100000, 500000, 200000, 50000, 0, SWAP));
    let result = Harness::new(responses).kill_with(1234, true, false, false);
    assert!(result.ok);
    assert_eq!(result.reclaimable, Some(400 * MIB));
    assert_eq!(result.reclaimed, Some(0));
}

#[test]
fn executables_are_derived_from_the_command() {
    let rows = [
        row(10, "/usr/local/bin/node", 60 * MIB, "/usr/local/lib/server.js --port 3000"),
        row(11, "/opt/My", 59 * MIB, "Tool/bin/tool run"),
        row(12, "bare-command", 58 * MIB, "--flag"),
        row(13, "/Applications/Foo.app/Contents/Resources/helper", 57 * MIB, "-x"),
    ];
    let names: Vec<String> = Harness::with_ps(&rows).list().iter().map(|p| p.name.clone()).collect();
    assert_eq!(names, vec!["server.js", "tool", "bare-command", "helper"]);
}

#[test]
fn list_sorting_supports_name_pid_cpu_and_mem() {
    let rows = [row(30, "beta", 70 * MIB, "/beta"), row(10, "Alpha", 90 * MIB, "/Alpha"), row(20, "alpha", 80 * MIB, "/alpha")];
    let list = Harness::with_ps(&rows).list();
    let order = |key: &str| sort_processes(list.clone(), key).iter().map(|p| p.pid).collect::<Vec<_>>();
    assert_eq!(order("pid"), vec![10, 20, 30]);
    assert_eq!(order("name"), vec![20, 10, 30]);
    assert_eq!(order("mem"), vec![10, 20, 30]);
    assert_eq!(order("anything"), vec![10, 20, 30]);
}
