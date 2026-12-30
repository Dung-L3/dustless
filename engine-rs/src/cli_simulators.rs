use crate::cli::{Args, emit};
use crate::render::{Printer, bytes_of};
use crate::runner::{RunResult, system_run_for};
use crate::simulators::{
    DeviceOutcome, SIMCTL_DELETE, SimulatorDeletion, SimulatorReport, delete_unavailable_simulators, developer_tools_installed,
    list_simulators, simulator_running, simulators_exit_code,
};
use crate::util::{Ctx, PLATFORM};
use std::time::Duration;

const LIST_TIMEOUT: Duration = Duration::from_secs(30);
const DELETE_TIMEOUT: Duration = Duration::from_secs(300);

fn fixture() -> Option<String> {
    if std::env::var("DUSTLESS_UI_TESTING").as_deref() != Ok("1") {
        return None;
    }
    std::env::var("DUSTLESS_SIMCTL_FIXTURE").ok().filter(|file| !file.is_empty())
}

fn fixture_run(file: &str, args: &[&str]) -> RunResult {
    if args.get(1) == Some(&SIMCTL_DELETE[1]) {
        return RunResult { ok: true, code: 0, out: String::new(), err: String::new() };
    }
    match std::fs::read_to_string(file) {
        Ok(out) => RunResult { ok: true, code: 0, out, err: String::new() },
        Err(_) => RunResult { ok: false, code: 1, out: String::new(), err: "fixture unreadable".to_string() },
    }
}

pub fn run_simulators(ctx: &Ctx, args: &Args, printer: &Printer) -> Result<i32, String> {
    let seam = fixture();
    let list = |cmd: &str, argv: &[&str]| match &seam {
        Some(file) => fixture_run(file, argv),
        None => system_run_for(cmd, argv, LIST_TIMEOUT),
    };
    let delete = |cmd: &str, argv: &[&str]| match &seam {
        Some(file) => fixture_run(file, argv),
        None => system_run_for(cmd, argv, DELETE_TIMEOUT),
    };
    let tools = || seam.is_some() || developer_tools_installed();
    let result = if args.flag("delete-unavailable") {
        delete_unavailable_simulators(args.flag("confirm"), &list, &delete, &simulator_running, PLATFORM, &ctx.home, &tools)
    } else {
        list_simulators(&list, PLATFORM, &ctx.home, &tools)
    };
    if args.flag("json") {
        emit(&result);
    } else {
        print_simulators(printer, &result);
    }
    Ok(simulators_exit_code(&result))
}

fn size(bytes: Option<u64>) -> String {
    format!("{:>9}", bytes.map(bytes_of).unwrap_or_else(|| "—".to_string()))
}

fn print_simulators(printer: &Printer, result: &SimulatorReport) {
    printer.say(&printer.bold(&format!("\ndustless simulators — {}", result.platform)));
    let refused_with_devices = result.deletion.as_ref().is_some_and(|deletion| deletion.status == "refused") && !result.devices.is_empty();
    if result.status != "ok" {
        let mark = if result.status == "unsupported" { printer.paint("33", "–") } else { printer.paint("31", "✖") };
        printer.say(&format!("  {mark} {}", result.message.as_deref().unwrap_or(&result.status)));
    } else if result.deletion.is_none() || refused_with_devices {
        print_devices(printer, result);
    }
    if let Some(deletion) = &result.deletion {
        print_deletion(printer, deletion);
    }
    printer.say("");
}

fn print_devices(printer: &Printer, result: &SimulatorReport) {
    if result.devices.is_empty() {
        printer.say(&printer.dim("  không có simulator nào bị mất runtime"));
        return;
    }
    for device in &result.devices {
        printer.say(&format!("  {}  {} · {}  {}", size(device.bytes), device.name, device.runtime, printer.dim(&device.udid)));
        if let Some(why) = &device.availability_error {
            printer.say(&format!("  {}  {}", " ".repeat(9), printer.dim(why)));
        }
    }
    printer.say(&format!("  {}", printer.bold(&format!("tổng {} thiết bị · {}", result.devices.len(), bytes_of(result.total_bytes)))));
}

fn mark(printer: &Printer, entry: &DeviceOutcome) -> String {
    match entry.status.as_str() {
        "deleted" => printer.paint("32", "✔"),
        "failed" => printer.paint("31", "✖"),
        _ => printer.paint("33", "–"),
    }
}

fn print_deletion(printer: &Printer, deletion: &SimulatorDeletion) {
    if deletion.status == "refused" {
        printer.say(&format!("  {} {}", printer.paint("33", "⛔"), deletion.detail));
        return;
    }
    if deletion.status == "none" {
        printer.say(&format!("  {}", printer.dim(&deletion.detail)));
        return;
    }
    for entry in &deletion.outcomes {
        printer.say(&format!("  {} {}  {} · {}  {}", mark(printer, entry), size(entry.bytes), entry.name, entry.runtime, printer.dim(&entry.udid)));
        if let Some(detail) = &entry.detail {
            printer.say(&format!("  {}  {}", " ".repeat(11), printer.dim(detail)));
        }
    }
    if deletion.status == "failed" {
        printer.say(&format!("  {} {}", printer.paint("31", "✖"), deletion.detail));
    }
    printer.say(&format!("  {}", printer.bold(&format!("đã giải phóng {}", bytes_of(deletion.freed_bytes)))));
}
