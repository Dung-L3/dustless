use dustless::awdl::*;
use dustless::power::*;
use dustless::runner::RunResult;
use std::cell::RefCell;
use std::collections::HashMap;

type Call = (String, Vec<String>);

struct Stub {
    calls: RefCell<Vec<Call>>,
    presets: HashMap<String, (bool, String, String)>,
}

fn ok_out(text: &str) -> (bool, String, String) {
    (true, text.to_string(), String::new())
}

fn bad(err: &str) -> (bool, String, String) {
    (false, String::new(), err.to_string())
}

impl Stub {
    fn new(presets: &[(String, (bool, String, String))]) -> Stub {
        Stub { calls: RefCell::new(Vec::new()), presets: presets.iter().cloned().collect() }
    }

    fn run(&self, cmd: &str, args: &[&str]) -> RunResult {
        self.calls.borrow_mut().push((cmd.to_string(), args.iter().map(|a| a.to_string()).collect()));
        let preset = self.presets.get(&format!("{cmd} {}", args.join(" "))).cloned().unwrap_or((true, String::new(), String::new()));
        RunResult { ok: preset.0, code: if preset.0 { 0 } else { 1 }, out: preset.1, err: preset.2 }
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }
}

fn call(cmd: &str, args: &[&str]) -> Call {
    (cmd.to_string(), args.iter().map(|a| a.to_string()).collect())
}

const ACTIVE: &str = "awdl0: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500\n\tstatus: active\n";
const DOWN: &str = "awdl0: flags=8822<BROADCAST,SMART,SIMPLEX,MULTICAST> mtu 1500\n";

fn ifconfig_state(text: &str) -> Vec<(String, (bool, String, String))> {
    vec![(format!("{IFCONFIG} {AWDL_INTERFACE}"), ok_out(text))]
}

fn set(stub: &Stub, on: bool, root: bool, platform: &str, ifconfig: &str) -> AwdlReport {
    let run = |cmd: &str, args: &[&str]| stub.run(cmd, args);
    set_awdl(on, &run, &move || root, platform, ifconfig)
}

#[test]
fn awdl_state_is_on_off_or_absent() {
    let on = Stub::new(&ifconfig_state(ACTIVE));
    assert_eq!(read_awdl_state(&|c: &str, a: &[&str]| on.run(c, a), "mac", IFCONFIG), "on");
    let off = Stub::new(&ifconfig_state(DOWN));
    assert_eq!(read_awdl_state(&|c: &str, a: &[&str]| off.run(c, a), "mac", IFCONFIG), "off");
    let missing = Stub::new(&[(format!("{IFCONFIG} {AWDL_INTERFACE}"), bad("ifconfig: interface awdl0 does not exist"))]);
    assert_eq!(read_awdl_state(&|c: &str, a: &[&str]| missing.run(c, a), "mac", IFCONFIG), "absent");
    for platform in ["linux", "win"] {
        let none = Stub::new(&[]);
        assert_eq!(read_awdl_state(&|c: &str, a: &[&str]| none.run(c, a), platform, IFCONFIG), "absent");
        assert!(none.calls().is_empty());
    }
}

#[test]
fn awdl_status_reads_and_never_writes() {
    let stub = Stub::new(&ifconfig_state(ACTIVE));
    let report = awdl_status(&|c: &str, a: &[&str]| stub.run(c, a), "mac", IFCONFIG);
    assert_eq!(serde_json::to_string(&report).unwrap(), r#"{"platform":"mac","interface":"awdl0","state":"on","changed":false,"outcome":null}"#);
    assert_eq!(stub.calls(), vec![call(IFCONFIG, &[AWDL_INTERFACE])]);
}

#[test]
fn set_awdl_as_root_touches_the_interface_directly() {
    let stub = Stub::new(&[]);
    let report = set(&stub, false, true, "mac", IFCONFIG);
    assert!(report.changed);
    assert_eq!(report.state, "off");
    assert_eq!(report.outcome.as_ref().unwrap().status, "ran");
    assert_eq!(stub.calls()[0], call(IFCONFIG, &[AWDL_INTERFACE, "down"]));
    assert!(stub.calls().iter().all(|c| c.0 != "sudo"));
    let on = Stub::new(&ifconfig_state(ACTIVE));
    let report = set(&on, true, true, "mac", IFCONFIG);
    assert_eq!(report.state, "on");
    assert!(report.outcome.unwrap().detail.contains("AirDrop"));
}

#[test]
fn set_awdl_as_a_normal_user_escalates_through_sudo_n() {
    let stub = Stub::new(&[]);
    assert!(set(&stub, false, false, "mac", IFCONFIG).changed);
    assert_eq!(stub.calls()[0], call("sudo", &["-n", IFCONFIG, AWDL_INTERFACE, "down"]));
}

#[test]
fn awdl_refusals_failures_and_stale_rules_are_classified() {
    let key = "sudo -n /sbin/ifconfig awdl0 down".to_string();
    let password = Stub::new(&[(key.clone(), bad("sudo: a password is required"))]);
    let report = set(&password, false, false, "mac", IFCONFIG);
    assert_eq!(report.outcome.as_ref().unwrap().status, "refused");
    assert!(report.outcome.as_ref().unwrap().detail.contains("root"));
    assert!(!report.changed);
    assert!(password.calls().iter().all(|c| !(c.0 == IFCONFIG && c.1.contains(&"down".to_string()))));
    let stale = Stub::new(&[(key, bad("sudo: sorry, user mac is not allowed to execute '/sbin/ifconfig awdl0 down' as root on host"))]);
    let report = set(&stale, false, false, "mac", IFCONFIG);
    assert_eq!(report.outcome.as_ref().unwrap().status, "refused");
    assert!(!report.outcome.unwrap().detail.contains("not allowed to execute"));
    let genuine = Stub::new(&[(format!("{IFCONFIG} {AWDL_INTERFACE} down"), bad("operation not permitted"))]);
    let report = set(&genuine, false, true, "mac", IFCONFIG);
    let outcome = report.outcome.unwrap();
    assert_eq!((outcome.status.as_str(), outcome.detail.as_str()), ("failed", "operation not permitted"));
}

#[test]
fn awdl_is_not_applicable_away_from_macos() {
    let stub = Stub::new(&[]);
    let report = set(&stub, false, true, "linux", IFCONFIG);
    assert_eq!(report.outcome.unwrap().status, "not-applicable");
    assert!(!report.changed);
    assert!(stub.calls().is_empty());
}

#[test]
fn the_injected_ifconfig_is_the_one_that_runs() {
    let stub = Stub::new(&[]);
    set(&stub, false, true, "mac", "/tmp/fake-ifconfig");
    assert_eq!(stub.calls()[0], call("/tmp/fake-ifconfig", &[AWDL_INTERFACE, "down"]));
    assert_eq!(stub.calls()[1], call("/tmp/fake-ifconfig", &[AWDL_INTERFACE]));
    let escalated = Stub::new(&[]);
    set(&escalated, true, false, "mac", "/tmp/fake-ifconfig");
    assert_eq!(escalated.calls()[0], call("sudo", &["-n", "/tmp/fake-ifconfig", AWDL_INTERFACE, "up"]));
}

#[test]
fn the_awdl_rule_is_exact_and_refuses_hostile_executables() {
    let privilege = awdl_privilege("mac", IFCONFIG).unwrap();
    assert_eq!(privilege.path, AWDL_PRIVILEGE_PATH);
    assert_eq!(privilege.allowed, vec!["/sbin/ifconfig awdl0 down", "/sbin/ifconfig awdl0 up"]);
    assert_eq!(privilege.rule, "mac ALL=(root) NOPASSWD: /sbin/ifconfig awdl0 down, /sbin/ifconfig awdl0 up\n");
    assert!(!AWDL_PRIVILEGE_PATH.rsplit('/').next().unwrap().contains('.'));
    for value in [
        "/tmp/evil\nmac ALL=(root) NOPASSWD: /bin/sh\n#", "/sbin/ifconfig\nmac ALL=(root) NOPASSWD: /bin/sh", "/sbin/ifconfig\r", "/sbin/ifconfig\0", "/sbin/ifconfig awdl0 down",
        "/sbin/ifconfig\tawdl0", "/sbin/ifconfig;rm -rf /", "/sbin/ifconfig|id", "/sbin/ifconfig&", "/sbin/ifconfig$HOME", "/sbin/ifconfig>out", "/sbin/ifconfig<input",
        "/sbin/ifconfig(x)", "/sbin/ifconfig{x}", "/sbin/ifconfig[0]", "/sbin/ifconfig*", "/sbin/ifconfig?", "/sbin/ifconfig!", "/sbin/ifconfig#x", "/sbin/ifconfig\\x",
        "/sbin/ifconfig'x'", "/sbin/ifconfig\"x\"", "/sbin/ifconfig`x`", "ifconfig", "./ifconfig", "../sbin/ifconfig", "/usr/sbin/ifconfig", "/sbin/ifconfig/", "/tmp/evil",
    ] {
        assert!(awdl_privilege("mac", value).is_err(), "{value:?}");
    }
    for user in ["", "ALL", "a b", "mac ALL=(root) NOPASSWD: /bin/sh", "mac\nroot ALL=(root) NOPASSWD: /bin/sh"] {
        assert!(awdl_privilege(user, IFCONFIG).is_err());
    }
}

const AC: &str = "Now drawing from 'AC Power'\n";
const BATTERY: &str = "Now drawing from 'Battery Power'\n";
const ACTIVE_ON: &str = "System-wide power settings:\nCurrently in use:\n lowpowermode         1\n";
const ACTIVE_OFF: &str = "System-wide power settings:\nCurrently in use:\n lowpowermode         0\n";
const CUSTOM_ON: &str = "Battery Power:\n lowpowermode         1\nAC Power:\n lowpowermode         0\n";
const CUSTOM_OFF: &str = "Battery Power:\n lowpowermode         0\nAC Power:\n lowpowermode         0\n";

fn pmset(batt: &str, active: &str, custom: &str) -> Vec<(String, (bool, String, String))> {
    vec![
        (format!("{PMSET} -g batt"), ok_out(batt)),
        (format!("{PMSET} -g"), ok_out(active)),
        (format!("{PMSET} -g custom"), ok_out(custom)),
    ]
}

fn set_power(stub: &Stub, on: bool, root: bool, platform: &str) -> PowerReport {
    let run = |cmd: &str, args: &[&str]| stub.run(cmd, args);
    set_low_power_mode(on, &run, &move || root, platform)
}

fn state(stub: &Stub, platform: &str) -> PowerState {
    read_power(&|c: &str, a: &[&str]| stub.run(c, a), platform)
}

#[test]
fn power_reads_the_source_the_active_mode_and_the_battery_setting() {
    let stub = Stub::new(&pmset(BATTERY, ACTIVE_ON, CUSTOM_ON));
    assert_eq!(state(&stub, "mac"), PowerState { on_battery: Some(true), low_power_mode_active: Some(true), low_power_mode_battery: Some(true) });
    let ac = Stub::new(&pmset(AC, ACTIVE_OFF, CUSTOM_OFF));
    assert_eq!(state(&ac, "mac"), PowerState { on_battery: Some(false), low_power_mode_active: Some(false), low_power_mode_battery: Some(false) });
    let split = Stub::new(&pmset(AC, ACTIVE_OFF, CUSTOM_ON));
    let read = state(&split, "mac");
    assert_eq!((read.low_power_mode_battery, read.low_power_mode_active), (Some(true), Some(false)));
}

#[test]
fn a_failed_power_read_is_none_not_a_guessed_zero() {
    let presets = vec![
        (format!("{PMSET} -g batt"), bad("boom")),
        (format!("{PMSET} -g"), bad("boom")),
        (format!("{PMSET} -g custom"), bad("boom")),
    ];
    let stub = Stub::new(&presets);
    assert_eq!(state(&stub, "mac"), PowerState { on_battery: None, low_power_mode_active: None, low_power_mode_battery: None });
    let linux = Stub::new(&[]);
    assert_eq!(state(&linux, "linux").on_battery, None);
    assert!(linux.calls().is_empty());
}

#[test]
fn power_status_only_reads() {
    let stub = Stub::new(&pmset(AC, ACTIVE_OFF, CUSTOM_OFF));
    let report = power_status(&|c: &str, a: &[&str]| stub.run(c, a), "mac");
    assert!(!report.changed);
    assert!(report.outcome.is_none());
    assert!(stub.calls().iter().all(|c| c.1[0] == "-g" && c.0 != "sudo"));
}

#[test]
fn set_low_power_mode_as_root_calls_pmset_and_verifies_the_battery_setting() {
    let stub = Stub::new(&pmset(AC, ACTIVE_OFF, CUSTOM_OFF));
    let report = set_power(&stub, false, true, "mac");
    assert!(report.changed);
    assert_eq!(report.outcome.unwrap().status, "ran");
    assert_eq!(stub.calls()[0], call(PMSET, &["-b", "lowpowermode", "0"]));
    assert!(stub.calls().iter().all(|c| c.0 != "sudo"));
}

#[test]
fn set_low_power_mode_as_a_normal_user_escalates_and_does_not_claim_an_unverified_change() {
    let stub = Stub::new(&pmset(BATTERY, ACTIVE_OFF, CUSTOM_OFF));
    assert!(set_power(&stub, false, false, "mac").changed);
    assert_eq!(stub.calls()[0], call("sudo", &["-n", PMSET, "-b", "lowpowermode", "0"]));
    let unchanged = Stub::new(&pmset(BATTERY, ACTIVE_OFF, CUSTOM_OFF));
    let report = set_power(&unchanged, true, true, "mac");
    assert!(!report.changed);
    let outcome = report.outcome.unwrap();
    assert_eq!(outcome.status, "failed");
    assert!(outcome.detail.contains("still off"));
}

#[test]
fn power_refusals_stale_rules_and_failures_are_classified() {
    let mut refused = pmset(BATTERY, ACTIVE_ON, CUSTOM_ON);
    refused.push((format!("sudo -n {PMSET} -b lowpowermode 0"), bad("sudo: a password is required")));
    let stub = Stub::new(&refused);
    let report = set_power(&stub, false, false, "mac");
    assert_eq!(report.outcome.as_ref().unwrap().status, "refused");
    assert!(report.outcome.unwrap().detail.contains("root"));
    assert!(!report.changed);
    assert!(stub.calls().iter().all(|c| !(c.0 == PMSET && c.1[0] == "-b")));
    let mut stale = pmset(BATTERY, ACTIVE_ON, CUSTOM_ON);
    stale.push((format!("sudo -n {PMSET} -b lowpowermode 0"), bad("sudo: sorry, user mac is not allowed to execute '/usr/bin/pmset -b lowpowermode 0' as root")));
    let report = set_power(&Stub::new(&stale), false, false, "mac");
    assert_eq!(report.outcome.as_ref().unwrap().status, "refused");
    assert!(!report.outcome.unwrap().detail.contains("not allowed to execute"));
    let mut genuine = pmset(BATTERY, ACTIVE_ON, CUSTOM_ON);
    genuine.push((format!("{PMSET} -b lowpowermode 0"), bad("pmset: operation not permitted")));
    let outcome = set_power(&Stub::new(&genuine), false, true, "mac").outcome.unwrap();
    assert_eq!((outcome.status.as_str(), outcome.detail.as_str()), ("failed", "pmset: operation not permitted"));
}

#[test]
fn power_is_not_applicable_away_from_macos() {
    let stub = Stub::new(&[]);
    let report = set_power(&stub, false, true, "linux");
    assert_eq!(report.outcome.unwrap().status, "not-applicable");
    assert!(!report.changed);
    assert!(stub.calls().is_empty());
}

#[test]
fn the_power_rule_allows_exactly_the_two_battery_commands() {
    let privilege = power_privilege("mac").unwrap();
    assert_eq!(privilege.path, POWER_PRIVILEGE_PATH);
    assert_eq!(privilege.allowed, vec!["/usr/bin/pmset -b lowpowermode 0", "/usr/bin/pmset -b lowpowermode 1"]);
    assert_eq!(privilege.rule, "mac ALL=(root) NOPASSWD: /usr/bin/pmset -b lowpowermode 0, /usr/bin/pmset -b lowpowermode 1\n");
    assert_eq!(POWER_COMMAND_ALLOWLIST, ["/usr/bin/pmset"]);
    assert_eq!(privilege.rule.split('\n').count(), 2);
    assert!(power_privilege("mac\nroot ALL=(root) NOPASSWD: /bin/sh").is_err());
}
