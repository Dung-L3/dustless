use crate::runner::Runner;
use regex_lite::Regex;
use std::collections::{HashMap, HashSet};

pub const NETWORKSETUP: &str = "/usr/sbin/networksetup";
pub const IPCONFIG: &str = "/usr/sbin/ipconfig";
pub const ARP: &str = "/usr/sbin/arp";
pub const NET_COMMAND_ALLOWLIST: [&str; 3] = [NETWORKSETUP, IPCONFIG, ARP];

pub const OP_IDS: [&str; 6] = ["flush-dns", "reset-dns", "renew-dhcp", "clear-arp", "reset-mtu", "flush-routing"];

#[derive(Clone, Copy, Debug)]
pub struct Op {
    pub id: &'static str,
    pub label: &'static str,
    pub advanced: bool,
    pub targets_interface: bool,
    pub can_interrupt: bool,
}

pub const OPS: [Op; 6] = [
    Op { id: "flush-dns", label: "flush the DNS cache", advanced: false, targets_interface: false, can_interrupt: false },
    Op { id: "reset-dns", label: "reset DNS servers to DHCP-provided values", advanced: true, targets_interface: true, can_interrupt: true },
    Op { id: "renew-dhcp", label: "renew the DHCP lease", advanced: true, targets_interface: true, can_interrupt: true },
    Op { id: "clear-arp", label: "clear the ARP cache", advanced: true, targets_interface: false, can_interrupt: false },
    Op { id: "reset-mtu", label: "reset MTU to the default (1500)", advanced: true, targets_interface: true, can_interrupt: true },
    Op { id: "flush-routing", label: "flush stale routing-cache entries", advanced: true, targets_interface: false, can_interrupt: false },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub cmd: String,
    pub args: Vec<String>,
}

fn step(cmd: &str, args: &[&str]) -> Step {
    Step { cmd: cmd.to_string(), args: args.iter().map(|a| a.to_string()).collect() }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetInfo {
    pub iface: Option<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
    pub service: String,
    pub solo_route: bool,
}

pub fn build_steps(id: &str, info: &NetInfo, platform: &str) -> Vec<Step> {
    let iface = info.iface.as_deref().unwrap_or("");
    let service = info.service.as_str();
    match (id, platform) {
        ("flush-dns", "mac") => vec![step("dscacheutil", &["-flushcache"]), step("killall", &["-HUP", "mDNSResponder"])],
        ("flush-dns", "win") => vec![step("ipconfig", &["/flushdns"])],
        ("flush-dns", _) => vec![step("resolvectl", &["flush-caches"])],
        ("reset-dns", "mac") => vec![step(NETWORKSETUP, &["-setdnsservers", service, "Empty"])],
        ("reset-dns", "win") => vec![step("netsh", &["interface", "ip", "set", "dnsservers", &format!("name={iface}"), "source=dhcp"])],
        ("reset-dns", _) => vec![step("resolvectl", &["revert", iface])],
        ("renew-dhcp", "mac") => vec![step(IPCONFIG, &["set", iface, "DHCP"])],
        ("renew-dhcp", "win") => vec![step("ipconfig", &["/renew"])],
        ("renew-dhcp", _) => vec![step("dhclient", &["-r", iface]), step("dhclient", &[iface])],
        ("clear-arp", "mac") => vec![step(ARP, &["-d", "-a"])],
        ("clear-arp", "win") => vec![step("arp", &["-d", "*"])],
        ("clear-arp", _) => vec![step("ip", &["-s", "-s", "neigh", "flush", "all"])],
        ("reset-mtu", "mac") => vec![step(NETWORKSETUP, &["-setMTU", service, "1500"])],
        ("reset-mtu", "win") => vec![step("netsh", &["interface", "ipv4", "set", "subinterface", iface, "mtu=1500", "store=persistent"])],
        ("reset-mtu", _) => vec![step("ip", &["link", "set", iface, "mtu", "1500"])],
        ("flush-routing", "linux") => vec![step("ip", &["route", "flush", "cache"])],
        _ => Vec::new(),
    }
}

pub fn net_privilege_steps(info: &NetInfo) -> Vec<Step> {
    ["reset-dns", "renew-dhcp", "clear-arp", "reset-mtu"].iter().flat_map(|id| build_steps(id, info, "mac")).collect()
}

fn first(text: &str, pattern: &str) -> Option<String> {
    Regex::new(pattern).ok()?.captures(text)?.get(1).map(|m| m.as_str().to_string())
}

fn all(text: &str, pattern: &str) -> Vec<String> {
    let Ok(re) = Regex::new(pattern) else { return Vec::new() };
    re.captures_iter(text).filter_map(|c| c.get(1)).map(|m| m.as_str().to_string()).filter(|v| !v.is_empty()).collect()
}

fn count(text: &str, pattern: &str) -> usize {
    Regex::new(pattern).map(|re| re.find_iter(text).count()).unwrap_or(0)
}

fn dedup(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items.into_iter().filter(|item| seen.insert(item.clone())).collect()
}

pub fn inspect(platform: &str, run: Runner) -> NetInfo {
    match platform {
        "win" => inspect_win(run),
        "linux" => inspect_linux(run),
        _ => inspect_mac(run),
    }
}

fn inspect_mac(run: Runner) -> NetInfo {
    let route = run("route", &["-n", "get", "default"]);
    let iface = first(&route.out, r"(?m)^\s*interface:\s*(\S+)");
    let gateway = first(&route.out, r"(?m)^\s*gateway:\s*(\S+)");
    let dns = dedup(all(&run("scutil", &["--dns"]).out, r"(?m)^\s*nameserver\[\d+\]\s*:\s*(\S+)"));
    let ports = run("networksetup", &["-listallhardwareports"]);
    let mut service = service_for(&ports.out, iface.as_deref());
    if let (Some(name), true) = (iface.as_deref(), service.is_empty()) {
        let order = run("networksetup", &["-listnetworkserviceorder"]);
        service = service_for_order(&order.out, name);
    }
    let routes = run("netstat", &["-rn", "-f", "inet"]);
    NetInfo { iface, gateway, dns, service, solo_route: count(&routes.out, r"(?m)^default\s") <= 1 }
}

fn inspect_linux(run: Runner) -> NetInfo {
    let route = run("ip", &["route", "show", "default"]);
    let iface = first(&route.out, r"\sdev\s+(\S+)");
    let gateway = first(&route.out, r"\svia\s+(\S+)");
    let dns = all(&run("cat", &["/etc/resolv.conf"]).out, r"(?m)^\s*nameserver\s+(\S+)");
    let solo_route = count(&route.out, r"(?m)^default\s") <= 1;
    NetInfo { service: iface.clone().unwrap_or_default(), iface, gateway, dns, solo_route }
}

fn inspect_win(run: Runner) -> NetInfo {
    let route = run("route", &["print", "0.0.0.0"]);
    let line = route.out.lines().find(|l| Regex::new(r"^\s*0\.0\.0\.0\s+0\.0\.0\.0\s").map(|re| re.is_match(l)).unwrap_or(false)).unwrap_or("");
    let cols: Vec<&str> = line.split_whitespace().collect();
    let gateway = cols.get(2).map(|c| c.to_string());
    let iface = cols.get(3).map(|c| c.to_string());
    let dns = all(&run("ipconfig", &["/all"]).out, r"DNS Servers[^\r\n]*?:?\s*(\d+\.\d+\.\d+\.\d+)");
    let solo_route = count(&route.out, r"(?m)^\s*0\.0\.0\.0\s+0\.0\.0\.0\s") <= 1;
    NetInfo { service: iface.clone().unwrap_or_default(), iface, gateway, dns, solo_route }
}

fn service_for(text: &str, iface: Option<&str>) -> String {
    let Some(iface) = iface else { return String::new() };
    let mut devices: HashMap<String, String> = HashMap::new();
    let mut current = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(port) = line.strip_prefix("Hardware Port:") {
            if !port.trim().is_empty() {
                current = port.trim().to_string();
            }
        }
        if let Some(device) = line.strip_prefix("Device:") {
            let device = device.trim();
            if !device.is_empty() && !device.contains(char::is_whitespace) && !current.is_empty() {
                devices.insert(device.to_string(), current.clone());
            }
        }
    }
    devices.get(iface).cloned().unwrap_or_default()
}

fn service_for_order(text: &str, iface: &str) -> String {
    let named = Regex::new(r"^\(\d+\)\s*(.+)$").expect("pattern compiles");
    let device = Regex::new(r"\bDevice:\s*([^)\s]+)").expect("pattern compiles");
    let mut current = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(found) = named.captures(line) {
            let name = found.get(1).map(|m| m.as_str()).unwrap_or("");
            current = name.trim_end().trim_end_matches("(*)").trim().to_string();
            continue;
        }
        if let Some(found) = device.captures(line) {
            if found.get(1).map(|m| m.as_str()) == Some(iface) && !current.is_empty() {
                return current;
            }
        }
    }
    String::new()
}
