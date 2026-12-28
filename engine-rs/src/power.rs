use crate::runner::{Runner, needs_consent};
use crate::sudoers::{Privilege, privilege, sudoers_path};
use regex_lite::Regex;
use serde::Serialize;

pub const PMSET: &str = "/usr/bin/pmset";
pub const POWER_COMMAND_ALLOWLIST: [&str; 1] = [PMSET];
pub const POWER_PRIVILEGE_PATH: &str = "/etc/sudoers.d/dustless-power";

const ROOT_HINT: &str = "cần quyền root — cài quy tắc sudo giới hạn trong app Dustless, hoặc chạy lại bằng sudo";

#[derive(Clone, Debug, Serialize)]
pub struct PowerOutcome {
    pub status: String,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerState {
    pub on_battery: Option<bool>,
    pub low_power_mode_active: Option<bool>,
    pub low_power_mode_battery: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerReport {
    pub platform: String,
    pub on_battery: Option<bool>,
    pub low_power_mode_active: Option<bool>,
    pub low_power_mode_battery: Option<bool>,
    pub changed: bool,
    pub outcome: Option<PowerOutcome>,
}

const UNKNOWN: PowerState = PowerState { on_battery: None, low_power_mode_active: None, low_power_mode_battery: None };

fn read_flag(text: &str, key: &str) -> Option<bool> {
    let re = Regex::new(&format!(r"(?m)^\s*{key}\s+([01])\s*$")).ok()?;
    re.captures(text).and_then(|c| c.get(1)).map(|m| m.as_str() == "1")
}

fn battery_value(trimmed: &str) -> Option<bool> {
    let rest = trimmed.strip_prefix("lowpowermode")?;
    let value = rest.trim_start_matches(char::is_whitespace);
    if value.len() == rest.len() {
        return None;
    }
    match value {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

fn read_battery_flag(text: &str) -> Option<bool> {
    let mut in_battery = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "Battery Power:" {
            in_battery = true;
            continue;
        }
        if in_battery && trimmed.ends_with(':') && !trimmed.starts_with("lowpowermode") {
            in_battery = false;
        }
        if in_battery && trimmed.starts_with("lowpowermode") {
            if let Some(value) = battery_value(trimmed) {
                return Some(value);
            }
        }
    }
    None
}

fn drawing_source(text: &str) -> Option<String> {
    let re = Regex::new(r"drawing from '([^']+)'").ok()?;
    re.captures(text).and_then(|c| c.get(1)).map(|m| m.as_str().to_string())
}

pub fn read_power(run: Runner, platform: &str) -> PowerState {
    if platform != "mac" {
        return UNKNOWN;
    }
    let batt = run(PMSET, &["-g", "batt"]);
    let current = run(PMSET, &["-g"]);
    let custom = run(PMSET, &["-g", "custom"]);
    let source = if batt.ok { drawing_source(&batt.out) } else { None };
    PowerState {
        on_battery: source.map(|s| s.contains("Battery")),
        low_power_mode_active: if current.ok { read_flag(&current.out, "lowpowermode") } else { None },
        low_power_mode_battery: if custom.ok { read_battery_flag(&custom.out) } else { None },
    }
}

fn build(platform: &str, state: PowerState, changed: bool, outcome: Option<(&str, String)>) -> PowerReport {
    PowerReport {
        platform: platform.to_string(),
        on_battery: state.on_battery,
        low_power_mode_active: state.low_power_mode_active,
        low_power_mode_battery: state.low_power_mode_battery,
        changed,
        outcome: outcome.map(|(status, detail)| PowerOutcome { status: status.to_string(), detail }),
    }
}

pub fn power_status(run: Runner, platform: &str) -> PowerReport {
    build(platform, read_power(run, platform), false, None)
}

pub fn set_low_power_mode(on: bool, run: Runner, root: &dyn Fn() -> bool, platform: &str) -> PowerReport {
    if platform != "mac" {
        return build(platform, UNKNOWN, false, Some(("not-applicable", "Low Power Mode only exists on macOS".to_string())));
    }
    let target = if on { "1" } else { "0" };
    let escalate = !root();
    let res = if escalate { run("sudo", &["-n", PMSET, "-b", "lowpowermode", target]) } else { run(PMSET, &["-b", "lowpowermode", target]) };
    let state = read_power(run, platform);
    let changed = state.low_power_mode_battery == Some(on);
    if changed {
        return build(platform, state, true, Some(("ran", format!("Low Power Mode on battery: {}", if on { "on" } else { "off" }))));
    }
    if !res.ok {
        let consent = escalate && needs_consent(&res.err);
        let detail = if consent {
            ROOT_HINT.to_string()
        } else if res.err.trim().is_empty() {
            "pmset failed".to_string()
        } else {
            res.err.trim().to_string()
        };
        return build(platform, state, false, Some((if consent { "refused" } else { "failed" }, detail)));
    }
    let observed = match state.low_power_mode_battery {
        None => "unreadable",
        Some(true) => "still on",
        Some(false) => "still off",
    };
    build(platform, state, false, Some(("failed", format!("pmset exited 0 but Low Power Mode on battery is {observed}"))))
}

pub fn power_privilege(user: &str) -> Result<Privilege, String> {
    let path = sudoers_path(PMSET, &POWER_COMMAND_ALLOWLIST)?;
    let allowed = vec![format!("{path} -b lowpowermode 0"), format!("{path} -b lowpowermode 1")];
    privilege(user, POWER_PRIVILEGE_PATH, allowed)
}
