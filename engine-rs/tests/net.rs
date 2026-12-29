use dustless::net::*;
use dustless::netops::*;
use dustless::runner::RunResult;
use dustless::sudoers::*;
use std::cell::RefCell;
use std::collections::HashMap;

type Call = (String, Vec<String>);

#[derive(Clone, Default)]
struct Preset {
    ok: Option<bool>,
    out: Option<String>,
    err: Option<String>,
}

fn out(text: &str) -> Preset {
    Preset { out: Some(text.to_string()), ..Preset::default() }
}

fn failing(err: &str) -> Preset {
    Preset { ok: Some(false), err: Some(err.to_string()), ..Preset::default() }
}

fn call(cmd: &str, args: &[&str]) -> Call {
    (cmd.to_string(), args.iter().map(|a| a.to_string()).collect())
}

fn base(platform: &str) -> Vec<(&'static str, &'static str)> {
    match platform {
        "mac" => vec![
            ("route -n get default", "   route to: default\n    gateway: 192.168.1.1\n  interface: en0\n"),
            ("scutil --dns", "resolver #1\n  nameserver[0] : 1.1.1.1\n  nameserver[1] : 1.0.0.1\n"),
            ("networksetup -listallhardwareports", "Hardware Port: Wi-Fi\nDevice: en0\n"),
            ("netstat -rn -f inet", "default            192.168.1.1        UGScg                 en0\n"),
        ],
        "linux" => vec![("ip route show default", "default via 192.168.1.1 dev en0\n"), ("cat /etc/resolv.conf", "nameserver 1.1.1.1\n")],
        _ => vec![("route print 0.0.0.0", "0.0.0.0 0.0.0.0 192.168.1.1 en0\n"), ("ipconfig /all", "DNS Servers . . . . . . . . . . . : 1.1.1.1\n")],
    }
}

struct Stub {
    platform: &'static str,
    calls: RefCell<Vec<Call>>,
    overrides: HashMap<String, Preset>,
}

impl Stub {
    fn new(platform: &'static str, overrides: &[(&str, Preset)]) -> Stub {
        Stub { platform, calls: RefCell::new(Vec::new()), overrides: overrides.iter().map(|(k, v)| (k.to_string(), v.clone())).collect() }
    }

    fn run(&self, cmd: &str, args: &[&str]) -> RunResult {
        self.calls.borrow_mut().push(call(cmd, args));
        let key = format!("{cmd} {}", args.join(" "));
        let preset = self.overrides.get(&key).cloned().or_else(|| base(self.platform).iter().find(|(k, _)| *k == key).map(|(_, v)| out(v))).unwrap_or_default();
        let ok = preset.ok.unwrap_or(true);
        RunResult { ok, code: if ok { 0 } else { 1 }, out: preset.out.unwrap_or_default(), err: preset.err.unwrap_or_default() }
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }

    fn has(&self, wanted: &Call) -> bool {
        self.calls().contains(wanted)
    }

    fn net(&self, ops: Option<&[&str]>, dry_run: bool, force: bool, root: bool) -> NetReport {
        let options = NetOptions { ops: ops.map(|list| list.iter().map(|s| s.to_string()).collect()), dry_run, force, platform: self.platform };
        let run = |cmd: &str, args: &[&str]| self.run(cmd, args);
        net(&options, &run, &move || root)
    }
}

fn writes() -> Vec<(&'static str, &'static str, Call)> {
    let mut all: Vec<(&'static str, &'static str, Call)> = Vec::new();
    let table: [(&'static str, [(&'static str, Call); 3]); 4] = [
        (
            "reset-dns",
            [
                ("mac", call(NETWORKSETUP, &["-setdnsservers", "Wi-Fi", "Empty"])),
                ("linux", call("resolvectl", &["revert", "en0"])),
                ("win", call("netsh", &["interface", "ip", "set", "dnsservers", "name=en0", "source=dhcp"])),
            ],
        ),
        (
            "renew-dhcp",
            [("mac", call(IPCONFIG, &["set", "en0", "DHCP"])), ("linux", call("dhclient", &["-r", "en0"])), ("win", call("ipconfig", &["/renew"]))],
        ),
        (
            "clear-arp",
            [("mac", call(ARP, &["-d", "-a"])), ("linux", call("ip", &["-s", "-s", "neigh", "flush", "all"])), ("win", call("arp", &["-d", "*"]))],
        ),
        (
            "reset-mtu",
            [
                ("mac", call(NETWORKSETUP, &["-setMTU", "Wi-Fi", "1500"])),
                ("linux", call("ip", &["link", "set", "en0", "mtu", "1500"])),
                ("win", call("netsh", &["interface", "ipv4", "set", "subinterface", "en0", "mtu=1500", "store=persistent"])),
            ],
        ),
    ];
    for (id, rows) in table {
        for (platform, step) in rows {
            all.push((id, platform, step));
        }
    }
    all.push(("flush-routing", "linux", call("ip", &["route", "flush", "cache"])));
    all
}

fn advanced_writes(calls: &[Call]) -> Vec<Call> {
    let known: Vec<Call> = writes().into_iter().map(|(_, _, c)| c).collect();
    calls.iter().filter(|c| known.contains(c)).cloned().collect()
}

fn flush_call(platform: &str) -> Call {
    match platform {
        "mac" => call("dscacheutil", &["-flushcache"]),
        "linux" => call("resolvectl", &["flush-caches"]),
        _ => call("ipconfig", &["/flushdns"]),
    }
}

fn mac_info() -> NetInfo {
    NetInfo { iface: Some("en0".to_string()), gateway: Some("192.168.1.1".to_string()), dns: vec![], service: "Wi-Fi".to_string(), solo_route: true }
}

fn with_service(service: &str) -> NetInfo {
    NetInfo { service: service.to_string(), ..mac_info() }
}

#[test]
fn the_default_path_flushes_dns_and_never_writes_anything_advanced() {
    for platform in ["mac", "linux", "win"] {
        let stub = Stub::new(platform, &[]);
        let report = stub.net(None, false, false, true);
        assert_eq!(report.outcomes.iter().map(|o| o.op.as_str()).collect::<Vec<_>>(), vec!["flush-dns"]);
        assert_eq!(report.outcomes[0].status, "ran");
        assert!(stub.has(&flush_call(platform)));
        assert!(advanced_writes(&stub.calls()).is_empty());
    }
}

#[test]
fn a_flush_is_ran_when_only_the_root_half_is_skipped_and_failed_when_everything_fails() {
    let partial = Stub::new("mac", &[("killall -HUP mDNSResponder", failing("Operation not permitted"))]);
    let report = partial.net(None, false, false, false);
    assert_eq!(report.outcomes[0].status, "ran");
    assert!(report.outcomes[0].detail.contains("needs root"));
    let none = Stub::new("mac", &[("dscacheutil -flushcache", failing("boom")), ("killall -HUP mDNSResponder", failing("boom"))]);
    let report = none.net(None, false, false, false);
    assert_eq!(report.outcomes[0].status, "failed");
    assert_eq!(report.outcomes[0].detail, "boom");
}

#[test]
fn advanced_selection_follows_the_flags() {
    let mut flags = NetFlags { advanced: true, ..NetFlags::default() };
    assert_eq!(select_ops(&flags), Some(vec![]));
    flags.advanced = false;
    assert_eq!(select_ops(&flags), None);
    flags.reset_mtu = true;
    flags.clear_arp = true;
    assert_eq!(select_ops(&flags), Some(vec!["clear-arp".to_string(), "reset-mtu".to_string()]));
}

#[test]
fn an_empty_ops_list_changes_nothing_and_issues_only_reads() {
    for platform in ["mac", "linux", "win"] {
        let stub = Stub::new(platform, &[]);
        let report = stub.net(Some(&[]), false, false, false);
        assert!(report.outcomes.is_empty());
        let reads: &[&str] = match platform {
            "mac" => &["route", "scutil", "networksetup", "netstat"],
            "linux" => &["ip", "cat"],
            _ => &["route", "ipconfig"],
        };
        assert!(stub.calls().iter().all(|c| reads.contains(&c.0.as_str())));
        assert!(advanced_writes(&stub.calls()).is_empty());
    }
}

#[test]
fn each_advanced_operation_is_individually_addressable_on_every_platform() {
    for platform in ["mac", "linux", "win"] {
        for id in ["reset-dns", "renew-dhcp", "clear-arp", "reset-mtu", "flush-routing"] {
            let stub = Stub::new(platform, &[]);
            let report = stub.net(Some(&[id]), false, true, true);
            assert_eq!(report.outcomes[0].op, id);
            if id == "flush-routing" && platform != "linux" {
                assert_eq!(report.outcomes[0].status, "not-applicable");
                assert!(report.outcomes[0].detail.contains("route cache"));
                assert!(advanced_writes(&stub.calls()).is_empty());
                continue;
            }
            assert_eq!(report.outcomes[0].status, "ran", "{id} on {platform}");
            let (_, _, expected) = writes().into_iter().find(|(wid, wplat, _)| *wid == id && *wplat == platform).unwrap();
            assert!(stub.has(&expected));
            for (other, other_platform, other_call) in writes() {
                if other != id && other_platform == platform {
                    assert!(!stub.has(&other_call));
                }
            }
        }
    }
}

#[test]
fn a_non_root_user_escalates_through_sudo_n_and_never_writes_bare() {
    let stub = Stub::new("mac", &[]);
    let report = stub.net(Some(&["reset-dns"]), false, true, false);
    assert_eq!(report.outcomes[0].status, "ran");
    let sudo: Vec<Call> = stub.calls().into_iter().filter(|c| c.0 == "sudo").collect();
    assert_eq!(sudo, vec![call("sudo", &["-n", NETWORKSETUP, "-setdnsservers", "Wi-Fi", "Empty"])]);
    assert!(stub.calls().iter().all(|c| c.0 != NETWORKSETUP));
}

fn sudo_key() -> String {
    format!("sudo -n {NETWORKSETUP} -setdnsservers Wi-Fi Empty")
}

#[test]
fn sudo_refusals_are_refused_failures_are_failed_and_stale_rules_are_refused() {
    let password = Stub::new("mac", &[(&sudo_key(), failing("sudo: a password is required"))]);
    let outcome = password.net(Some(&["reset-dns"]), false, true, false).outcomes.remove(0);
    assert_eq!(outcome.status, "refused");
    assert!(!outcome.detail.contains("password is required"));
    assert!(outcome.detail.contains("sudo"));
    assert!(password.calls().iter().all(|c| c.0 != NETWORKSETUP));
    let boom = Stub::new("mac", &[(&sudo_key(), failing("boom"))]);
    let outcome = boom.net(Some(&["reset-dns"]), false, true, false).outcomes.remove(0);
    assert_eq!((outcome.status.as_str(), outcome.detail.as_str()), ("failed", "boom"));
    let stale = Stub::new("mac", &[(&sudo_key(), failing("sudo: sorry, user mac is not allowed to execute '/usr/sbin/networksetup' as root on host"))]);
    let outcome = stale.net(Some(&["reset-dns"]), false, true, false).outcomes.remove(0);
    assert_eq!(outcome.status, "refused");
    assert!(!outcome.detail.contains("not allowed to execute"));
    assert_eq!(stale.calls().iter().filter(|c| c.0 == "sudo").count(), 1);
}

#[test]
fn every_escalated_advanced_op_classifies_a_stale_sudoers_rule_as_refused() {
    for id in ["reset-dns", "renew-dhcp", "clear-arp", "reset-mtu"] {
        let stub = Stub::new("mac", &[]);
        let info = inspect("mac", &|cmd: &str, args: &[&str]| stub.run(cmd, args));
        let step = &build_steps(id, &info, "mac")[0];
        let key = format!("sudo -n {} {}", step.cmd, step.args.join(" "));
        let denying = Stub::new("mac", &[(&key, failing("sudo: sorry, user mac is not allowed to execute 'x' as root"))]);
        let report = denying.net(Some(&[id]), false, true, false);
        assert_eq!(report.outcomes[0].status, "refused", "{id}");
    }
}

#[test]
fn the_solo_route_guard_refuses_before_any_escalation() {
    let solo = Stub::new("mac", &[]);
    let refused = solo.net(Some(&["reset-dns"]), false, false, false);
    assert_eq!(refused.outcomes[0].status, "refused");
    assert!(refused.outcomes[0].detail.contains("only route"));
    assert!(solo.calls().iter().all(|c| c.0 != "sudo"));
    assert!(advanced_writes(&solo.calls()).is_empty());
    let forced = Stub::new("mac", &[]);
    assert_eq!(forced.net(Some(&["reset-dns"]), false, true, true).outcomes[0].status, "ran");
    let multi = Stub::new("mac", &[("netstat -rn -f inet", out("default 192.168.1.1 en0\ndefault 10.0.0.1 en4\n"))]);
    assert_eq!(multi.net(Some(&["reset-dns"]), false, false, true).outcomes[0].status, "ran");
}

#[test]
fn a_hostile_interface_name_stays_one_argument() {
    let stub = Stub::new("mac", &[("route -n get default", out("gateway: 10.0.0.1\ninterface: en0;reboot\n"))]);
    stub.net(Some(&["renew-dhcp"]), false, true, true);
    assert!(stub.has(&call(IPCONFIG, &["set", "en0;reboot", "DHCP"])));
    assert!(stub.calls().iter().all(|c| !c.0.contains(' ')));
}

#[test]
fn dry_run_prints_the_plan_and_mutates_nothing() {
    let stub = Stub::new("mac", &[]);
    let report = stub.net(Some(&["reset-dns"]), true, false, true);
    assert_eq!(report.outcomes[0].status, "skipped");
    assert!(report.outcomes[0].detail.contains("would reset DNS servers"));
    assert_eq!(report.outcomes[0].before.as_deref(), Some("1.1.1.1, 1.0.0.1"));
    assert!(advanced_writes(&stub.calls()).is_empty());
    let default = Stub::new("mac", &[]);
    assert_eq!(default.net(None, true, false, false).outcomes[0].status, "skipped");
    assert!(default.calls().iter().all(|c| c.0 != "dscacheutil" && c.0 != "killall"));
}

const ORDER: &str = "An asterisk (*) denotes that a network service is disabled.\n(1) Wi-Fi\n(Hardware Port: Wi-Fi, Device: en0)\n\n(2) Thunderbolt Bridge\n(Hardware Port: Thunderbolt Bridge, Device: bridge0)\n\n(3) USB 10/100/1000 LAN (*)\n(Hardware Port: USB 10/100/1000 LAN, Device: en7)\n";

#[test]
fn the_service_falls_back_to_the_service_order_and_loses_the_disabled_asterisk() {
    let stub = Stub::new(
        "mac",
        &[
            ("route -n get default", out("gateway: 192.168.1.1\ninterface: en7\n")),
            ("networksetup -listallhardwareports", out("Hardware Port: Wi-Fi\nDevice: en0\n")),
            ("networksetup -listnetworkserviceorder", out(ORDER)),
        ],
    );
    let info = inspect("mac", &|cmd: &str, args: &[&str]| stub.run(cmd, args));
    assert_eq!((info.iface.as_deref(), info.service.as_str()), (Some("en7"), "USB 10/100/1000 LAN"));
    let privilege = net_privilege("mac", &net_privilege_steps(&info)).unwrap();
    assert_eq!(privilege.allowed[0], format!("{NETWORKSETUP} -setdnsservers \"USB 10/100/1000 LAN\" Empty"));
}

#[test]
fn a_device_in_neither_list_has_no_service_and_no_rule() {
    let stub = Stub::new(
        "mac",
        &[
            ("route -n get default", out("gateway: 192.168.1.1\ninterface: en9\n")),
            ("networksetup -listnetworkserviceorder", out(ORDER)),
        ],
    );
    let info = inspect("mac", &|cmd: &str, args: &[&str]| stub.run(cmd, args));
    assert_eq!(info.service, "");
    assert!(net_privilege("mac", &net_privilege_steps(&info)).is_err());
    assert!(stub.calls().iter().any(|c| c.1.iter().any(|a| a == "-listnetworkserviceorder")));
}

#[test]
fn the_hardware_port_list_is_preferred_and_needs_no_second_lookup() {
    let stub = Stub::new(
        "mac",
        &[("networksetup -listallhardwareports", out("Hardware Port: My Wi-Fi\nDevice: en0\n")), ("networksetup -listnetworkserviceorder", out(ORDER))],
    );
    let info = inspect("mac", &|cmd: &str, args: &[&str]| stub.run(cmd, args));
    assert_eq!(info.service, "My Wi-Fi");
    assert!(stub.calls().iter().all(|c| !c.1.iter().any(|a| a == "-listnetworkserviceorder")));
}

#[test]
fn exit_status_is_non_zero_only_for_refused_or_failed() {
    let of = |statuses: &[&str]| -> Vec<NetOutcome> {
        statuses
            .iter()
            .map(|s| NetOutcome { op: "reset-dns".to_string(), status: s.to_string(), detail: String::new(), before: None, after: None })
            .collect()
    };
    assert_eq!(net_exit_code(&of(&["refused", "refused"])), 1);
    assert_eq!(net_exit_code(&of(&["ran", "failed"])), 1);
    assert_eq!(net_exit_code(&of(&["ran", "skipped", "not-applicable"])), 0);
    assert_eq!(net_exit_code(&of(&[])), 0);
}

#[test]
fn the_report_is_built_from_the_stub_and_dedupes_nameservers() {
    let stub = Stub::new(
        "mac",
        &[
            ("route -n get default", out("gateway: 10.0.0.1\ninterface: en7\n")),
            ("scutil --dns", out("resolver #1\n  nameserver[0] : 9.9.9.9\nresolver #2\n  nameserver[0] : 9.9.9.9\n  nameserver[1] : 1.1.1.1\n")),
        ],
    );
    let report = stub.net(Some(&[]), false, false, false);
    assert_eq!(report.iface.as_deref(), Some("en7"));
    assert_eq!(report.gateway.as_deref(), Some("10.0.0.1"));
    assert_eq!(report.dns, vec!["9.9.9.9", "1.1.1.1"]);
    let rejecting = Stub::new("mac", &[(&format!("{NETWORKSETUP} -setdnsservers Wi-Fi Empty"), failing("stub rejected"))]);
    let outcome = rejecting.net(Some(&["reset-dns"]), false, true, true).outcomes.remove(0);
    assert_eq!((outcome.status.as_str(), outcome.detail.as_str()), ("failed", "stub rejected"));
}

#[test]
fn net_privilege_allows_exactly_the_four_advanced_commands() {
    let privilege = net_privilege("mac", &net_privilege_steps(&mac_info())).unwrap();
    assert_eq!(privilege.path, "/etc/sudoers.d/dustless-net");
    assert_eq!(
        privilege.allowed,
        vec![
            format!("{NETWORKSETUP} -setdnsservers Wi-Fi Empty"),
            format!("{IPCONFIG} set en0 DHCP"),
            format!("{ARP} -d -a"),
            format!("{NETWORKSETUP} -setMTU Wi-Fi 1500"),
        ]
    );
    assert_eq!(
        privilege.rule,
        "mac ALL=(root) NOPASSWD: /usr/sbin/networksetup -setdnsservers Wi-Fi Empty, /usr/sbin/ipconfig set en0 DHCP, /usr/sbin/arp -d -a, /usr/sbin/networksetup -setMTU Wi-Fi 1500\n"
    );
    assert!(!privilege.rule.contains('*'));
}

#[test]
fn a_service_with_spaces_is_quoted_and_hostile_services_are_refused() {
    let quoted = net_privilege("mac", &net_privilege_steps(&with_service("USB 10/100/1000 LAN"))).unwrap();
    assert_eq!(quoted.allowed[0], format!("{NETWORKSETUP} -setdnsservers \"USB 10/100/1000 LAN\" Empty"));
    assert_eq!(quoted.allowed[3], format!("{NETWORKSETUP} -setMTU \"USB 10/100/1000 LAN\" 1500"));
    assert_eq!(quoted.allowed[1], format!("{IPCONFIG} set en0 DHCP"));
    for service in [
        "Wi\"Fi", "Wi-Fi # x", "Wi-Fi\nALL=(root) ALL", "", "Wi*Fi", "Wi?Fi", "Wi-Fi[0-9]", "Wi\\Fi", "Wi-Fi;rm", "Wi-Fi|cat", "Wi-Fi&", "Wi-Fi$HOME", "Wi-Fi`id`",
        "Wi-Fi>out", "Wi-Fi<input", "Wi-Fi(1)", "Wi-Fi{1}", "Wi-Fi!", "Wi-Fi'x'", "Wi-Fi,rm", "Wi\tFi",
    ] {
        assert!(net_privilege("mac", &net_privilege_steps(&with_service(service))).is_err(), "{service:?}");
    }
}

#[test]
fn an_absent_interface_or_account_refuses_to_produce_a_rule() {
    let no_iface = NetInfo { iface: None, ..mac_info() };
    assert!(net_privilege("mac", &net_privilege_steps(&no_iface)).is_err());
    for user in ["", "ALL", "a b", "a,b", "mac ALL=(root) NOPASSWD: /bin/sh"] {
        assert!(net_privilege(user, &net_privilege_steps(&mac_info())).is_err(), "{user:?}");
    }
}

#[test]
fn a_step_outside_the_allowlist_is_refused() {
    for cmd in ["/bin/sh", "/usr/bin/networksetup", "networksetup", "/usr/sbin/arp;id", "/usr/sbin/arp "] {
        assert!(net_privilege("mac", &[Step { cmd: cmd.to_string(), args: vec![] }]).is_err(), "{cmd:?}");
    }
    assert_eq!(NET_COMMAND_ALLOWLIST, ["/usr/sbin/networksetup", "/usr/sbin/ipconfig", "/usr/sbin/arp"]);
}

#[test]
fn the_sudoers_validator_refuses_every_character_that_can_change_a_rule() {
    for value in [
        "Wi\tFi", "Wi-Fi\nALL=(root) NOPASSWD: /bin/sh", "Wi-Fi\rALL", "Wi-Fi\0", "Wi-Fi\x01", "Wi-Fi\x1b", "Wi-Fi\x7f", "a;b", "a|b", "a&b", "a$b", "a`b", "a>b", "a<b",
        "a(b)", "a{b}", "a!b", "a'b", "a\"b", "a\\b", "a#b", "a,b", "Wi*Fi", "Wi?Fi", "Wi-Fi[0-9]",
    ] {
        assert!(sudoers_arg(value).is_err(), "{value:?}");
    }
    assert!(sudoers_rule("mac", &["/sbin/ifconfig \"a;b\"".to_string()]).is_err());
    assert!(sudoers_rule("mac", &["/sbin/ifconfig \"a b\"".to_string()]).is_ok());
    assert!(sudoers_rule("mac", &[]).is_err());
    assert!(sudoers_rule("mac", &["/sbin/ifconfig awdl0 down\nroot ALL=(root) NOPASSWD: /bin/sh".to_string()]).is_err());
    assert!(sudoers_rule("mac", &["/sbin/ifconfig awdl0 down, root ALL=(root) NOPASSWD: /bin/sh".to_string()]).is_err());
    assert!(sudoers_rule("mac", &["/sbin/ifconfig \"a\"b".to_string()]).is_err());
    assert!(sudoers_rule("mac", &["/sbin/ifconfig  awdl0".to_string()]).is_err());
}

#[test]
fn account_names_and_paths_are_validated() {
    for user in ["mac", "dung-le", "user_1", "a.b"] {
        assert!(valid_sudoers_user(user));
    }
    for user in ["", "a b", "a,b", "a\n b", "all: ALL=(root)", "-x", ".", "a\\b", "ALL", "all", "All", "aLL", "..", "mac\rALL=(root) ALL"] {
        assert!(!valid_sudoers_user(user), "{user:?}");
        assert!(sudoers_rule(user, &["/sbin/ifconfig awdl0 down".to_string()]).is_err());
    }
    assert!(!valid_sudoers_user(&"a".repeat(33)));
    let allow = ["/sbin/ifconfig"];
    assert!(sudoers_path("/sbin/ifconfig", &allow).is_ok());
    for path in ["/bin/sh", "/usr/sbin/ifconfig", "sbin/ifconfig"] {
        assert!(sudoers_path(path, &allow).is_err());
    }
}
