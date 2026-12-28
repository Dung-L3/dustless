use crate::awdl::{AwdlReport, IFCONFIG, awdl_privilege, awdl_status, set_awdl};
use crate::cli::{Args, emit};
use crate::net::{NetFlags, NetOptions, NetReport, net, net_exit_code, net_privilege, select_ops};
use crate::netops::{inspect, net_privilege_steps};
use crate::power::{PowerReport, power_privilege, power_status, set_low_power_mode};
use crate::render::{Printer, write_out};
use crate::runner::{is_root, system_run};
use crate::sudoers::{Privilege, valid_sudoers_user};
use crate::rules::{config_dir, defect, load_rules, user_rules_path};
use crate::util::{Ctx, PLATFORM};
use serde_json::{Map, Value};
use std::io::Write;

fn account() -> Result<String, String> {
    let user = std::env::var("USER").unwrap_or_default();
    if valid_sudoers_user(&user) { Ok(user) } else { Err(format!("không dùng được \"{user}\" cho quy tắc sudoers")) }
}

fn print_privilege(args: &Args, privilege: &Privilege) -> i32 {
    if args.flag("json") {
        emit(privilege);
    } else {
        write_out(&privilege.rule);
    }
    0
}

fn net_privilege_out(args: &Args) -> Result<i32, String> {
    if PLATFORM != "mac" {
        return Err("quy tắc sudoers cho net chỉ áp dụng trên macOS".to_string());
    }
    let user = account()?;
    let info = inspect(PLATFORM, &system_run);
    if info.iface.is_none() || info.service.is_empty() {
        return Err(format!(
            "không phân giải được dịch vụ mạng hiện tại (interface: {}, service: {}) — không in được quy tắc sudo chính xác",
            info.iface.as_deref().unwrap_or("?"),
            if info.service.is_empty() { "?" } else { info.service.as_str() }
        ));
    }
    let privilege = net_privilege(&user, &net_privilege_steps(&info))?;
    Ok(print_privilege(args, &privilege))
}

pub fn run_net(args: &Args, printer: &Printer) -> Result<i32, String> {
    if args.flag("print-privilege") {
        return net_privilege_out(args);
    }
    let flags = NetFlags {
        advanced: args.flag("advanced"),
        flush_dns: args.flag("flush-dns"),
        reset_dns: args.flag("reset-dns"),
        renew_dhcp: args.flag("renew-dhcp"),
        clear_arp: args.flag("clear-arp"),
        reset_mtu: args.flag("reset-mtu"),
        flush_routing: args.flag("flush-routing"),
    };
    let options = NetOptions { ops: select_ops(&flags), dry_run: args.flag("dry-run"), force: args.flag("force"), platform: PLATFORM };
    let report = net(&options, &system_run, &is_root);
    print_net(args, printer, &report);
    Ok(net_exit_code(&report.outcomes))
}

fn print_net(args: &Args, printer: &Printer, report: &NetReport) {
    if args.flag("json") {
        emit(report);
        return;
    }
    let unknown = printer.dim("không rõ");
    printer.say(&printer.bold(&format!("\ndustless net — {}", report.platform)));
    printer.say(&format!("  interface  {}", report.iface.clone().unwrap_or_else(|| unknown.clone())));
    printer.say(&format!("  gateway    {}", report.gateway.clone().unwrap_or_else(|| unknown.clone())));
    printer.say(&format!("  dns        {}", if report.dns.is_empty() { unknown } else { report.dns.join(", ") }));
    if report.outcomes.is_empty() {
        printer.say(&printer.dim("\nkhông có thao tác nào được chọn — `dustless net` (mặc định) chỉ flush DNS cache."));
        printer.say(&printer.dim("thao tác nâng cao chạy từng cái một: --reset-dns --renew-dhcp --clear-arp --reset-mtu --flush-routing"));
        return;
    }
    printer.say("");
    for outcome in &report.outcomes {
        let mark = match outcome.status.as_str() {
            "ran" => printer.paint("32", "✔"),
            "failed" => printer.paint("31", "✖"),
            "refused" => printer.paint("33", "⛔"),
            _ => printer.paint("33", "–"),
        };
        printer.say(&format!("{mark} {} {}", printer.dim(&crate::render::pad_end(&outcome.op, 12)), outcome.detail));
        if let (Some(before), Some(after)) = (&outcome.before, &outcome.after) {
            printer.say(&format!("  {}", printer.dim(&format!("{before} → {after}"))));
        }
    }
    printer.say("");
}

pub fn run_awdl(args: &Args, printer: &Printer) -> Result<i32, String> {
    if args.flag("print-privilege") {
        let user = account()?;
        return Ok(print_privilege(args, &awdl_privilege(&user, IFCONFIG)?));
    }
    let (on, off) = (args.flag("on"), args.flag("off"));
    if on && off {
        return Err("chọn một trong hai: --on hoặc --off".to_string());
    }
    let report = if on || off { set_awdl(on, &system_run, &is_root, PLATFORM, IFCONFIG) } else { awdl_status(&system_run, PLATFORM, IFCONFIG) };
    print_awdl(args, printer, &report);
    Ok(if report.outcome.as_ref().map(|o| o.status == "failed").unwrap_or(false) { 1 } else { 0 })
}

fn outcome_mark(printer: &Printer, status: &str) -> String {
    match status {
        "ran" => printer.paint("32", "✔"),
        "refused" => printer.paint("33", "⛔"),
        _ => printer.paint("31", "✖"),
    }
}

fn print_awdl(args: &Args, printer: &Printer, report: &AwdlReport) {
    if args.flag("json") {
        emit(report);
        return;
    }
    printer.say(&printer.bold(&format!("\ndustless awdl — {}", report.platform)));
    printer.say(&format!("  interface  {}", report.interface.clone().unwrap_or_else(|| printer.dim("không có"))));
    let state = match report.state.as_str() {
        "on" => "BẬT — AirDrop/Handoff chạy được".to_string(),
        "off" => printer.dim("TẮT — Wi-Fi ổn định"),
        _ => printer.dim("không có mặt"),
    };
    printer.say(&format!("  AWDL       {state}"));
    if let Some(outcome) = &report.outcome {
        printer.say(&format!("  {} {}", outcome_mark(printer, &outcome.status), outcome.detail));
    } else if report.state == "on" {
        printer.say(&printer.dim("  AWDL đang bật — có thể gây gai ping và rớt Wi-Fi. Tắt bằng: sudo dustless awdl --off"));
    }
    printer.say("");
}

pub fn run_power(args: &Args, printer: &Printer) -> Result<i32, String> {
    if args.flag("print-privilege") {
        if PLATFORM != "mac" {
            return Err("quy tắc sudoers cho power chỉ áp dụng trên macOS".to_string());
        }
        let user = account()?;
        return Ok(print_privilege(args, &power_privilege(&user)?));
    }
    let mode = args.opt("low-power-mode");
    if let Some(value) = mode {
        if value != "on" && value != "off" {
            return Err("--low-power-mode nhận on hoặc off".to_string());
        }
    }
    let report = match mode {
        None => power_status(&system_run, PLATFORM),
        Some(value) => set_low_power_mode(value == "on", &system_run, &is_root, PLATFORM),
    };
    print_power(args, printer, &report);
    Ok(if report.outcome.as_ref().map(|o| o.status == "failed").unwrap_or(false) { 1 } else { 0 })
}

fn print_power(args: &Args, printer: &Printer, report: &PowerReport) {
    if args.flag("json") {
        emit(report);
        return;
    }
    let unknown = || printer.dim("không rõ");
    let flag = |value: Option<bool>, yes: &str, no: &str| match value {
        None => unknown(),
        Some(true) => yes.to_string(),
        Some(false) => no.to_string(),
    };
    printer.say(&printer.bold(&format!("\ndustless power — {}", report.platform)));
    printer.say(&format!("  nguồn      {}", flag(report.on_battery, "pin", "sạc")));
    printer.say(&format!("  Low Power  {}", flag(report.low_power_mode_active, "bật", "tắt")));
    printer.say(&format!("  pin        {}", flag(report.low_power_mode_battery, "bật", "tắt")));
    if let Some(outcome) = &report.outcome {
        printer.say(&format!("  {} {}", outcome_mark(printer, &outcome.status), outcome.detail));
    }
    printer.say("");
}

fn yaml_text(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

pub fn rule_add(ctx: &Ctx, printer: &Printer, rest: &[&str]) -> Result<i32, String> {
    let usage = "dùng: dustless rule add <id> <green|yellow> <desc> <download|rebuild> <path>";
    let [id, tier, desc, recovery, patterns @ ..] = rest else { return Err(usage.to_string()) };
    if [id, tier, desc, recovery].iter().any(|field| field.is_empty()) || patterns.is_empty() {
        return Err(usage.to_string());
    }
    if *recovery != "download" && *recovery != "rebuild" {
        return Err("recovery phải là download hoặc rebuild".to_string());
    }
    let entries: Vec<Value> = patterns.iter().map(|pattern| Value::String(pattern.to_string())).collect();
    let mut paths = Map::new();
    paths.insert("all".to_string(), Value::Array(entries));
    let mut candidate = Map::new();
    for (key, value) in [("id", id), ("tier", tier), ("desc", desc), ("recoveryLabel", recovery)] {
        candidate.insert(key.to_string(), Value::String(value.to_string()));
    }
    candidate.insert("paths".to_string(), Value::Object(paths));
    if let Some(problem) = defect(ctx, &candidate, false) {
        return Err(format!("rule không hợp lệ: {problem}"));
    }
    let listed = if patterns.len() == 1 {
        yaml_text(patterns[0])
    } else {
        format!("[{}]", patterns.iter().map(|pattern| yaml_text(pattern)).collect::<Vec<_>>().join(", "))
    };
    let block = format!(
        "\n- id: {}\n  tier: {tier}\n  desc: {}\n  recoveryLabel: {recovery}\n  paths:\n    all: {listed}\n",
        yaml_text(id),
        yaml_text(desc)
    );
    let target = user_rules_path(ctx);
    std::fs::create_dir_all(config_dir(ctx)).map_err(|err| format!("{}: {err}", config_dir(ctx)))?;
    let mut file = std::fs::OpenOptions::new().append(true).create(true).open(&target).map_err(|err| format!("{target}: {err}"))?;
    file.write_all(block.as_bytes()).map_err(|err| format!("{target}: {err}"))?;
    printer.say(&format!("đã thêm {id} vào {target} ({} rule hợp lệ)", load_rules(ctx, None)?.len()));
    Ok(0)
}
