mod common;
use common::*;
use dustless::runner::RunResult;
use dustless::simulators::*;
use serde_json::{Value, json};
use std::cell::RefCell;

const A: &str = "11111111-AAAA-4AAA-8AAA-AAAAAAAAAAAA";
const B: &str = "22222222-BBBB-4BBB-8BBB-BBBBBBBBBBBB";
const C: &str = "33333333-CCCC-4CCC-8CCC-CCCCCCCCCCCC";
const OK: &str = "44444444-DDDD-4DDD-8DDD-DDDDDDDDDDDD";
const IOS: &str = "com.apple.CoreSimulator.SimRuntime.iOS-16-0";
const WATCH: &str = "com.apple.CoreSimulator.SimRuntime.watchOS-9-0";

fn entry(name: &str, udid: &str, available: bool) -> Value {
    if available {
        json!({ "name": name, "udid": udid, "isAvailable": true, "state": "Shutdown" })
    } else {
        json!({ "name": name, "udid": udid, "isAvailable": false, "state": "Shutdown", "availabilityError": "runtime profile not found" })
    }
}

fn simctl(devices: Value) -> String {
    json!({ "devices": devices }).to_string()
}

fn fixture() -> String {
    simctl(json!({
        IOS: [entry("iPhone 14", A, false), entry("iPhone 14 Pro", B, false), entry("iPhone 15", OK, true)],
        WATCH: [entry("Apple Watch", C, false)],
    }))
}

struct Fake {
    calls: RefCell<Vec<String>>,
    list: RefCell<RunResult>,
    delete: RefCell<RunResult>,
    on_delete: Box<dyn Fn()>,
}

fn result(ok: bool, code: i32, out: &str, err: &str) -> RunResult {
    RunResult { ok, code, out: out.to_string(), err: err.to_string() }
}

impl Fake {
    fn new() -> Fake {
        Fake {
            calls: RefCell::new(Vec::new()),
            list: RefCell::new(result(true, 0, &fixture(), "")),
            delete: RefCell::new(result(true, 0, "", "")),
            on_delete: Box::new(|| {}),
        }
    }

    fn with_list(self, preset: RunResult) -> Fake {
        *self.list.borrow_mut() = preset;
        self
    }

    fn with_delete(self, preset: RunResult) -> Fake {
        *self.delete.borrow_mut() = preset;
        self
    }

    fn on_delete(mut self, hook: impl Fn() + 'static) -> Fake {
        self.on_delete = Box::new(hook);
        self
    }

    fn run(&self, cmd: &str, args: &[&str]) -> RunResult {
        self.calls.borrow_mut().push(format!("{cmd} {}", args.join(" ")));
        if args.get(1) == Some(&"delete") {
            (self.on_delete)();
            return self.delete.borrow().clone();
        }
        self.list.borrow().clone()
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

fn list(fake: &Fake, platform: &str, home: &str) -> SimulatorReport {
    list_simulators(&|c: &str, a: &[&str]| fake.run(c, a), platform, home, &|| true)
}

fn delete(fake: &Fake, confirm: bool, running: Option<bool>, home: &str) -> SimulatorReport {
    let run = |c: &str, a: &[&str]| fake.run(c, a);
    delete_unavailable_simulators(confirm, &run, &run, &move || running, "mac", home, &|| true)
}

fn seed(sb: &Sandbox, udid: &str, bytes: usize) {
    sb.write_home(&format!("Library/Developer/CoreSimulator/Devices/{udid}/data/blob"), bytes);
}

fn device_path(sb: &Sandbox, udid: &str) -> String {
    sb.home_path(&format!("Library/Developer/CoreSimulator/Devices/{udid}"))
}

fn deletion(report: &SimulatorReport) -> &SimulatorDeletion {
    report.deletion.as_ref().expect("deletion present")
}

fn outcome<'a>(report: &'a SimulatorReport, udid: &str) -> &'a DeviceOutcome {
    deletion(report).outcomes.iter().find(|entry| entry.udid == udid).expect("outcome present")
}

#[test]
fn parsing_keeps_only_unavailable_devices_with_a_valid_udid() {
    let text = simctl(json!({ IOS: [entry("iPhone 14", A, false), entry("iPhone 15", OK, true), entry("evil", "../../etc", false)] }));
    let parsed = parse_unavailable(&text).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].udid, A);
    assert_eq!(parsed[0].runtime, IOS);
    assert_eq!(parsed[0].availability_error.as_deref(), Some("runtime profile not found"));
}

#[test]
fn parsing_rejects_empty_malformed_and_wrongly_shaped_output() {
    assert_eq!(parse_unavailable(&simctl(json!({}))).unwrap().len(), 0);
    assert_eq!(parse_unavailable(&simctl(json!({ IOS: [] }))).unwrap().len(), 0);
    for bad in ["not json", "[]", "{}", "null", r#"{"devices":{"x":"y"}}"#] {
        assert!(parse_unavailable(bad).is_none(), "{bad}");
    }
}

#[test]
fn the_allowlist_passes_only_the_two_simctl_shapes() {
    let fake = Fake::new();
    let inner = |c: &str, a: &[&str]| fake.run(c, a);
    let guard = allowlisted(&inner);
    assert!(guard(XCRUN, &SIMCTL_LIST).ok);
    assert!(guard(XCRUN, &SIMCTL_DELETE).ok);
    let refused: [(&str, &[&str]); 6] = [
        (XCRUN, &["simctl", "erase", "all"]),
        (XCRUN, &["simctl", "delete", "all"]),
        (XCRUN, &["simctl", "delete", "unavailable", "extra"]),
        (XCRUN, &["simctl", "list", "devices"]),
        ("xcrun", &SIMCTL_LIST),
        ("/bin/rm", &["-rf", "/"]),
    ];
    for (cmd, args) in refused {
        let out = guard(cmd, args);
        assert!(!out.ok);
        assert!(out.err.contains("not an allowed simulator command"));
    }
    assert_eq!(fake.calls().len(), 2);
}

#[test]
fn listing_measures_sizes_and_orders_largest_first() {
    let sb = sandbox();
    seed(&sb, A, 4096);
    seed(&sb, B, 40_960);
    let fake = Fake::new();
    let report = list(&fake, "mac", &sb.ctx.home);
    assert_eq!(fake.calls(), vec![format!("{XCRUN} simctl list devices -j")]);
    assert_eq!(report.status, "ok");
    let order: Vec<&str> = report.devices.iter().map(|d| d.udid.as_str()).collect();
    assert_eq!(order, vec![B, A, C]);
    assert_eq!(report.devices[0].path, device_path(&sb, B));
    assert!(report.devices[0].bytes.unwrap() >= 40_960);
    assert_eq!(report.devices[2].bytes, None);
    assert_eq!(report.total_bytes, report.devices[0].bytes.unwrap() + report.devices[1].bytes.unwrap());
    assert!(report.deletion.is_none());
}

#[test]
fn without_developer_tools_xcrun_is_never_started() {
    let sb = sandbox();
    let fake = Fake::new();
    let run = |c: &str, a: &[&str]| fake.run(c, a);
    let report = list_simulators(&run, "mac", &sb.ctx.home, &|| false);
    assert_eq!(report.status, "unavailable");
    assert!(report.message.as_deref().unwrap().contains("not installed"));
    let refused = delete_unavailable_simulators(true, &run, &run, &|| Some(false), "mac", &sb.ctx.home, &|| false);
    assert_eq!(refused.status, "unavailable");
    assert!(fake.calls().is_empty());
}

#[test]
fn an_empty_list_is_ok_with_a_zero_total() {
    let sb = sandbox();
    let fake = Fake::new().with_list(result(true, 0, &simctl(json!({})), ""));
    let report = list(&fake, "mac", &sb.ctx.home);
    assert_eq!((report.status.as_str(), report.devices.len(), report.total_bytes), ("ok", 0, 0));
}

#[test]
fn not_macos_is_unsupported_and_runs_nothing() {
    let sb = sandbox();
    let fake = Fake::new();
    let report = list(&fake, "linux", &sb.ctx.home);
    assert_eq!(report.status, "unsupported");
    assert!(fake.calls().is_empty());
    assert_eq!(simulators_exit_code(&report), 0);
}

#[test]
fn failures_are_unavailable_or_error_and_never_a_guessed_list() {
    let sb = sandbox();
    let home = sb.ctx.home.as_str();
    let silent = list(&Fake::new().with_list(result(false, -1, "", "")), "mac", home);
    assert_eq!(silent.status, "unavailable");
    assert_eq!(simulators_exit_code(&silent), 1);
    let missing = list(&Fake::new().with_list(result(false, 72, "", "xcrun: error: unable to find utility \"simctl\"")), "mac", home);
    assert_eq!(missing.status, "unavailable");
    let broken = list(&Fake::new().with_list(result(false, 3, "", "boom")), "mac", home);
    assert_eq!((broken.status.as_str(), broken.message.as_deref()), ("error", Some("boom")));
    let quiet = list(&Fake::new().with_list(result(false, 3, "", "")), "mac", home);
    assert_eq!(quiet.message.as_deref(), Some("xcrun exited with code 3"));
    let garbage = list(&Fake::new().with_list(result(true, 0, "{oops", "")), "mac", home);
    assert_eq!(garbage.status, "error");
    assert!(garbage.devices.is_empty());
}

#[test]
fn deleting_refuses_without_confirm_and_runs_nothing() {
    let sb = sandbox();
    let fake = Fake::new();
    let report = delete(&fake, false, Some(false), &sb.ctx.home);
    assert_eq!(deletion(&report).status, "refused");
    assert_eq!(deletion(&report).reason.as_deref(), Some("confirm_required"));
    assert!(fake.calls().is_empty());
    assert_eq!(simulators_exit_code(&report), 1);
}

#[test]
fn deleting_refuses_while_simulator_runs_or_cannot_be_checked() {
    let sb = sandbox();
    seed(&sb, A, 4096);
    for (running, reason) in [(Some(true), "simulator_running"), (None, "busy_check_unavailable")] {
        let fake = Fake::new();
        let report = delete(&fake, true, running, &sb.ctx.home);
        assert_eq!(deletion(&report).reason.as_deref(), Some(reason));
        assert_eq!(report.devices.len(), 3);
        assert_eq!(fake.calls().len(), 1);
        assert!(exists(&device_path(&sb, A)));
    }
}

#[test]
fn deleting_with_nothing_unavailable_runs_nothing() {
    let sb = sandbox();
    let fake = Fake::new().with_list(result(true, 0, &simctl(json!({})), ""));
    let report = delete(&fake, true, Some(false), &sb.ctx.home);
    assert_eq!(deletion(&report).status, "none");
    assert_eq!(fake.calls().len(), 1);
    assert_eq!(simulators_exit_code(&report), 0);
}

#[test]
fn each_device_is_reported_and_only_gone_devices_count_as_freed() {
    let sb = sandbox();
    seed(&sb, A, 4096);
    seed(&sb, B, 40_960);
    seed(&sb, C, 8192);
    let sized = list(&Fake::new(), "mac", &sb.ctx.home);
    let size_of = |udid: &str| sized.devices.iter().find(|d| d.udid == udid).unwrap().bytes.unwrap();
    let (a, b) = (device_path(&sb, A), device_path(&sb, B));
    let fake = Fake::new().on_delete(move || {
        std::fs::remove_dir_all(&a).unwrap();
        std::fs::remove_dir_all(&b).unwrap();
    });
    let report = delete(&fake, true, Some(false), &sb.ctx.home);
    let shapes: Vec<String> = fake.calls().iter().map(|call| call.replace(&format!("{XCRUN} "), "")).collect();
    assert_eq!(shapes, vec!["simctl list devices -j", "simctl delete unavailable", "simctl list devices -j"]);
    assert_eq!((outcome(&report, A).status.as_str(), outcome(&report, A).bytes), ("deleted", Some(size_of(A))));
    assert_eq!((outcome(&report, B).status.as_str(), outcome(&report, B).bytes), ("deleted", Some(size_of(B))));
    assert_eq!((outcome(&report, C).status.as_str(), outcome(&report, C).bytes), ("still-present", Some(0)));
    assert!(outcome(&report, C).detail.as_deref().unwrap().contains("still exists"));
    assert_eq!(deletion(&report).status, "ran");
    assert_eq!(deletion(&report).freed_bytes, size_of(A) + size_of(B));
    assert!(exists(&device_path(&sb, C)));
    assert_eq!(simulators_exit_code(&report), 1);
}

#[test]
fn a_device_that_was_never_measured_is_deleted_with_unknown_bytes() {
    let sb = sandbox();
    let report = delete(&Fake::new(), true, Some(false), &sb.ctx.home);
    assert!(deletion(&report).outcomes.iter().all(|o| o.status == "deleted" && o.bytes.is_none()));
    assert_eq!(deletion(&report).freed_bytes, 0);
    assert_eq!(simulators_exit_code(&report), 0);
}

#[test]
fn a_failing_simctl_marks_devices_still_on_disk_as_failed() {
    let sb = sandbox();
    seed(&sb, A, 4096);
    let fake = Fake::new().with_delete(result(false, 1, "", "CoreSimulatorService busy"));
    let report = delete(&fake, true, Some(false), &sb.ctx.home);
    assert_eq!(deletion(&report).status, "failed");
    assert_eq!(deletion(&report).reason.as_deref(), Some("simctl_failed"));
    assert_eq!(deletion(&report).detail, "CoreSimulatorService busy");
    assert_eq!(outcome(&report, A).status, "failed");
    assert_eq!(outcome(&report, A).bytes, Some(0));
    assert!(exists(&device_path(&sb, A)));
    assert_eq!(simulators_exit_code(&report), 1);
}

#[test]
fn a_list_failure_before_deleting_stops_everything() {
    let sb = sandbox();
    let fake = Fake::new().with_list(result(true, 0, "garbage", ""));
    let report = delete(&fake, true, Some(false), &sb.ctx.home);
    assert_eq!(report.status, "error");
    assert!(report.deletion.is_none());
    assert_eq!(fake.calls().len(), 1);
}

#[cfg(target_os = "macos")]
mod cli {
    use super::*;

    fn fake_ps(sb: &Sandbox, listing: &str) -> String {
        let bin = sb.mkdir("fakebin");
        let line = listing.replace('\'', "");
        std::fs::write(format!("{bin}/ps"), format!("#!/bin/sh\nprintf '%s\\n' '{line}'\n")).unwrap();
        std::fs::write(format!("{bin}/tasklist"), "#!/bin/sh\nexit 1\n").unwrap();
        for name in ["ps", "tasklist"] {
            std::process::Command::new("chmod").args(["+x", &format!("{bin}/{name}")]).status().unwrap();
        }
        format!("{bin}:/usr/bin:/bin")
    }

    fn run(sb: &Sandbox, args: &[&str], path_env: &str) -> (Value, i32) {
        let file = sb.write("simctl.json", 0);
        std::fs::write(&file, fixture()).unwrap();
        let env = [("DUSTLESS_UI_TESTING", "1"), ("DUSTLESS_SIMCTL_FIXTURE", file.as_str()), ("PATH", path_env)];
        let out = sb.cli_with(args, &env);
        (json(&out), out.status.code().unwrap_or(-1))
    }

    #[test]
    fn the_fixture_seam_lists_devices_with_sizes_from_the_home() {
        let sb = sandbox();
        seed(&sb, A, 4096);
        let (report, code) = run(&sb, &["simulators", "--json"], &fake_ps(&sb, "/usr/bin/zsh"));
        assert_eq!(code, 0);
        assert_eq!(report["status"], "ok");
        assert_eq!(report["devices"].as_array().unwrap().len(), 3);
        assert_eq!(report["devices"][0]["udid"], A);
        assert!(report["devices"][0]["bytes"].as_u64().unwrap() >= 4096);
        assert!(report["deletion"].is_null());
    }

    #[test]
    fn a_running_simulator_app_refuses_the_delete() {
        let sb = sandbox();
        let ps = fake_ps(&sb, "/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/Simulator -psn_0_1");
        let (report, code) = run(&sb, &["simulators", "--delete-unavailable", "--confirm", "--json"], &ps);
        assert_eq!(code, 1);
        assert_eq!(report["deletion"]["status"], "refused");
        assert_eq!(report["deletion"]["reason"], "simulator_running");
    }

    #[test]
    fn without_confirm_the_delete_is_refused_before_anything_runs() {
        let sb = sandbox();
        let (report, code) = run(&sb, &["simulators", "--delete-unavailable", "--json"], &fake_ps(&sb, "/usr/bin/zsh"));
        assert_eq!(code, 1);
        assert_eq!(report["deletion"]["reason"], "confirm_required");
        assert_eq!(report["devices"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn an_idle_machine_runs_the_delete_and_reports_what_is_still_on_disk() {
        let sb = sandbox();
        seed(&sb, A, 4096);
        let (report, code) = run(&sb, &["simulators", "--delete-unavailable", "--confirm", "--json"], &fake_ps(&sb, "/usr/bin/zsh"));
        assert_eq!(code, 1);
        assert_eq!(report["deletion"]["status"], "ran");
        let outcomes = report["deletion"]["outcomes"].as_array().unwrap();
        assert_eq!(outcomes.len(), 3);
        assert!(outcomes.iter().all(|o| o["status"] == "still-present" || o["bytes"].is_null()));
    }
}
