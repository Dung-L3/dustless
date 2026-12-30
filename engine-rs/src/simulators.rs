use crate::busy::running_commands;
use crate::runner::{RunResult, Runner};
use crate::space::tree_usage;
use crate::util::{is_not_found, join};
use serde::Serialize;
use serde_json::Value;
use std::fs;

pub const XCRUN: &str = "/usr/bin/xcrun";
pub const SIMCTL_LIST: [&str; 4] = ["simctl", "list", "devices", "-j"];
pub const SIMCTL_DELETE: [&str; 3] = ["simctl", "delete", "unavailable"];

const DEVICES_DIR: [&str; 4] = ["Library", "Developer", "CoreSimulator", "Devices"];
const NO_TOOL: [&str; 4] = ["unable to find utility", "no developer tools", "xcode-select", "requires xcode"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedDevice {
    pub name: String,
    pub udid: String,
    pub runtime: String,
    pub state: String,
    pub availability_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulatorDevice {
    pub name: String,
    pub udid: String,
    pub runtime: String,
    pub state: String,
    pub availability_error: Option<String>,
    pub path: String,
    pub bytes: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DeviceOutcome {
    pub udid: String,
    pub name: String,
    pub runtime: String,
    pub status: String,
    pub bytes: Option<u64>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulatorDeletion {
    pub status: String,
    pub reason: Option<String>,
    pub detail: String,
    pub outcomes: Vec<DeviceOutcome>,
    pub freed_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulatorReport {
    pub platform: String,
    pub status: String,
    pub message: Option<String>,
    pub devices: Vec<SimulatorDevice>,
    pub total_bytes: u64,
    pub deletion: Option<SimulatorDeletion>,
}

fn is_udid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(at, byte)| if matches!(at, 8 | 13 | 18 | 23) { *byte == b'-' } else { byte.is_ascii_hexdigit() })
}

fn text(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).unwrap_or("").to_string()
}

pub fn parse_unavailable(output: &str) -> Option<Vec<ParsedDevice>> {
    let body: Value = serde_json::from_str(output).ok()?;
    let devices = body.get("devices")?.as_object()?;
    let mut found = Vec::new();
    for (runtime, list) in devices {
        for entry in list.as_array()? {
            let Some(object) = entry.as_object() else { continue };
            if object.get("isAvailable") != Some(&Value::Bool(false)) {
                continue;
            }
            let Some(udid) = object.get("udid").and_then(Value::as_str).filter(|udid| is_udid(udid)) else { continue };
            let why = text(object.get("availabilityError")).trim().to_string();
            found.push(ParsedDevice {
                name: text(object.get("name")),
                udid: udid.to_string(),
                runtime: runtime.clone(),
                state: text(object.get("state")),
                availability_error: if why.is_empty() { None } else { Some(why) },
            });
        }
    }
    Some(found)
}

pub fn allowlisted<'a>(run: Runner<'a>) -> impl Fn(&str, &[&str]) -> RunResult + 'a {
    move |cmd, args| {
        let allowed = cmd == XCRUN && (args == SIMCTL_LIST || args == SIMCTL_DELETE);
        if allowed {
            return run(cmd, args);
        }
        RunResult { ok: false, code: -1, out: String::new(), err: format!("{cmd} {} is not an allowed simulator command", args.join(" ")) }
    }
}

fn report(platform: &str, status: &str, message: Option<&str>) -> SimulatorReport {
    SimulatorReport {
        platform: platform.to_string(),
        status: status.to_string(),
        message: message.map(str::to_string),
        devices: Vec::new(),
        total_bytes: 0,
        deletion: None,
    }
}

fn failure(platform: &str, res: &RunResult) -> SimulatorReport {
    let err = res.err.trim();
    let lower = err.to_lowercase();
    let unreachable = res.code == -1 && err.is_empty() && res.out.trim().is_empty();
    if unreachable || NO_TOOL.iter().any(|phrase| lower.contains(phrase)) {
        let message = if err.is_empty() { "xcrun did not start or did not answer in time" } else { err };
        return report(platform, "unavailable", Some(message));
    }
    let message = if err.is_empty() { format!("xcrun exited with code {}", res.code) } else { err.to_string() };
    report(platform, "error", Some(&message))
}

fn by_size(a: &SimulatorDevice, b: &SimulatorDevice) -> std::cmp::Ordering {
    let rank = |device: &SimulatorDevice| device.bytes.map(i128::from).unwrap_or(-1);
    rank(b).cmp(&rank(a)).then_with(|| a.udid.cmp(&b.udid))
}

fn measure(device: ParsedDevice, home: &str) -> SimulatorDevice {
    let mut path = home.to_string();
    for part in DEVICES_DIR.iter().copied().chain(std::iter::once(device.udid.as_str())) {
        path = join(&path, part);
    }
    let bytes = tree_usage(&path).map(|usage| usage.bytes);
    SimulatorDevice {
        name: device.name,
        udid: device.udid,
        runtime: device.runtime,
        state: device.state,
        availability_error: device.availability_error,
        path,
        bytes,
    }
}

pub fn developer_tools_installed() -> bool {
    std::path::Path::new("/var/db/xcode_select_link").exists() || std::path::Path::new("/Library/Developer/CommandLineTools").exists()
}

pub fn list_simulators(run: Runner, platform: &str, home: &str, tools: &dyn Fn() -> bool) -> SimulatorReport {
    if platform != "mac" {
        return report(platform, "unsupported", Some("Simulators only exist on macOS"));
    }
    if !tools() {
        return report(platform, "unavailable", Some("Xcode or its command line tools are not installed"));
    }
    let guarded = allowlisted(run);
    let res = guarded(XCRUN, &SIMCTL_LIST);
    if !res.ok {
        return failure(platform, &res);
    }
    let Some(parsed) = parse_unavailable(&res.out) else {
        return report(platform, "error", Some("xcrun simctl returned output that is not simulator JSON"));
    };
    let mut devices: Vec<SimulatorDevice> = parsed.into_iter().map(|device| measure(device, home)).collect();
    devices.sort_by(by_size);
    let total_bytes = devices.iter().map(|device| device.bytes.unwrap_or(0)).sum();
    SimulatorReport { platform: platform.to_string(), status: "ok".to_string(), message: None, devices, total_bytes, deletion: None }
}

pub fn simulator_running() -> Option<bool> {
    running_commands().map(|entries| entries.iter().any(|entry| entry.tools.contains("simulator")))
}

fn present(path: &str) -> bool {
    match fs::symlink_metadata(path) {
        Ok(_) => true,
        Err(err) => !is_not_found(&err),
    }
}

fn refused(mut base: SimulatorReport, reason: &str, detail: &str) -> SimulatorReport {
    base.deletion = Some(SimulatorDeletion {
        status: "refused".to_string(),
        reason: Some(reason.to_string()),
        detail: detail.to_string(),
        outcomes: Vec::new(),
        freed_bytes: 0,
    });
    base
}

fn delete_failure(res: &RunResult) -> String {
    let err = res.err.trim();
    if err.is_empty() { format!("simctl delete unavailable failed (exit {})", res.code) } else { err.to_string() }
}

fn outcome(device: &SimulatorDevice, res: &RunResult) -> DeviceOutcome {
    let make = |status: &str, bytes: Option<u64>, detail: Option<String>| DeviceOutcome {
        udid: device.udid.clone(),
        name: device.name.clone(),
        runtime: device.runtime.clone(),
        status: status.to_string(),
        bytes,
        detail,
    };
    if !present(&device.path) {
        return make("deleted", device.bytes, None);
    }
    if !res.ok {
        return make("failed", Some(0), Some(delete_failure(res)));
    }
    make("still-present", Some(0), Some("the device directory still exists after simctl delete unavailable".to_string()))
}

pub fn delete_unavailable_simulators(
    confirm: bool,
    list_run: Runner,
    delete_run: Runner,
    running: &dyn Fn() -> Option<bool>,
    platform: &str,
    home: &str,
    tools: &dyn Fn() -> bool,
) -> SimulatorReport {
    if platform != "mac" {
        return report(platform, "unsupported", Some("Simulators only exist on macOS"));
    }
    if !confirm {
        return refused(report(platform, "ok", None), "confirm_required", "--confirm is required to delete simulators");
    }
    let mut before = list_simulators(list_run, platform, home, tools);
    if before.status != "ok" {
        return before;
    }
    if before.devices.is_empty() {
        before.deletion = Some(SimulatorDeletion {
            status: "none".to_string(),
            reason: None,
            detail: "no unavailable simulators".to_string(),
            outcomes: Vec::new(),
            freed_bytes: 0,
        });
        return before;
    }
    match running() {
        None => return refused(before, "busy_check_unavailable", "could not check whether Simulator is running"),
        Some(true) => return refused(before, "simulator_running", "Simulator is running; quit it first"),
        Some(false) => {}
    }
    let res = allowlisted(delete_run)(XCRUN, &SIMCTL_DELETE);
    let outcomes: Vec<DeviceOutcome> = before.devices.iter().map(|device| outcome(device, &res)).collect();
    let mut after = list_simulators(list_run, platform, home, tools);
    let freed_bytes = outcomes.iter().filter(|entry| entry.status == "deleted").map(|entry| entry.bytes.unwrap_or(0)).sum();
    after.deletion = Some(SimulatorDeletion {
        status: if res.ok { "ran" } else { "failed" }.to_string(),
        reason: if res.ok { None } else { Some("simctl_failed".to_string()) },
        detail: if res.ok { "simctl delete unavailable finished".to_string() } else { delete_failure(&res) },
        outcomes,
        freed_bytes,
    });
    after
}

pub fn simulators_exit_code(result: &SimulatorReport) -> i32 {
    if result.status == "unavailable" || result.status == "error" {
        return 1;
    }
    let Some(deletion) = &result.deletion else { return 0 };
    if deletion.status == "refused" || deletion.status == "failed" {
        return 1;
    }
    if deletion.outcomes.iter().any(|entry| entry.status != "deleted") { 1 } else { 0 }
}
