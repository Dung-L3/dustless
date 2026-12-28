use crate::runner::{Runner, needs_consent};
use crate::sudoers::{Privilege, privilege, sudoers_path};
use regex_lite::Regex;
use serde::Serialize;

pub const AWDL_INTERFACE: &str = "awdl0";
pub const IFCONFIG: &str = "/sbin/ifconfig";
pub const IFCONFIG_ALLOWLIST: [&str; 1] = [IFCONFIG];
pub const AWDL_PRIVILEGE_PATH: &str = "/etc/sudoers.d/dustless-awdl";

const ROOT_HINT: &str = "cần quyền root — cài quy tắc sudo giới hạn trong app Dustless, hoặc chạy lại bằng sudo";

#[derive(Clone, Debug, Serialize)]
pub struct AwdlOutcome {
    pub status: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AwdlReport {
    pub platform: String,
    pub interface: Option<String>,
    pub state: String,
    pub changed: bool,
    pub outcome: Option<AwdlOutcome>,
}

pub fn read_awdl_state(run: Runner, platform: &str, ifconfig: &str) -> String {
    if platform != "mac" {
        return "absent".to_string();
    }
    let res = run(ifconfig, &[AWDL_INTERFACE]);
    if !res.ok {
        return if res.err.to_lowercase().contains("does not exist") { "absent" } else { "off" }.to_string();
    }
    let active = Regex::new(r"(?m)^\s*status:\s*active").map(|re| re.is_match(&res.out)).unwrap_or(false);
    if active { "on" } else { "off" }.to_string()
}

pub fn awdl_status(run: Runner, platform: &str, ifconfig: &str) -> AwdlReport {
    AwdlReport {
        platform: platform.to_string(),
        interface: if platform == "mac" { Some(AWDL_INTERFACE.to_string()) } else { None },
        state: read_awdl_state(run, platform, ifconfig),
        changed: false,
        outcome: None,
    }
}

fn report(platform: &str, interface: Option<&str>, state: String, changed: bool, status: &str, detail: String) -> AwdlReport {
    AwdlReport {
        platform: platform.to_string(),
        interface: interface.map(str::to_string),
        state,
        changed,
        outcome: Some(AwdlOutcome { status: status.to_string(), detail }),
    }
}

pub fn set_awdl(on: bool, run: Runner, root: &dyn Fn() -> bool, platform: &str, ifconfig: &str) -> AwdlReport {
    if platform != "mac" {
        return report(platform, None, "absent".to_string(), false, "not-applicable", "AWDL only exists on macOS".to_string());
    }
    let verb = if on { "up" } else { "down" };
    let escalate = !root();
    let res = if escalate { run("sudo", &["-n", ifconfig, AWDL_INTERFACE, verb]) } else { run(ifconfig, &[AWDL_INTERFACE, verb]) };
    let state = read_awdl_state(run, platform, ifconfig);
    if res.ok {
        let detail = if on {
            format!("{AWDL_INTERFACE} up — AirDrop/Handoff available")
        } else {
            format!("{AWDL_INTERFACE} down — Wi-Fi stays stable")
        };
        return report(platform, Some(AWDL_INTERFACE), state, true, "ran", detail);
    }
    let consent = escalate && needs_consent(&res.err);
    let detail = if consent {
        ROOT_HINT.to_string()
    } else if res.err.trim().is_empty() {
        format!("{ifconfig} {AWDL_INTERFACE} {verb} failed")
    } else {
        res.err.trim().to_string()
    };
    report(platform, Some(AWDL_INTERFACE), state, false, if consent { "refused" } else { "failed" }, detail)
}

pub fn awdl_privilege(user: &str, ifconfig: &str) -> Result<Privilege, String> {
    let path = sudoers_path(ifconfig, &IFCONFIG_ALLOWLIST)?;
    let allowed = vec![format!("{path} {AWDL_INTERFACE} down"), format!("{path} {AWDL_INTERFACE} up")];
    privilege(user, AWDL_PRIVILEGE_PATH, allowed)
}
