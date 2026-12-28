use crate::cli::{Args, emit};
use crate::ram::{ExecResult, KillOptions, KillResult, MemoryInfo, ProcessInfo, RamDeps, kill_process, memory_info, processes, sort_processes, system_kill};
use crate::render::{Printer, bytes_of, js_fixed_pad, pad_end, pad_start, write_out};
use crate::runner::system_run;
use serde::Serialize;
use std::time::Duration;

#[derive(Serialize)]
struct Snapshot<'a> {
    memory: &'a MemoryInfo,
    processes: &'a [ProcessInfo],
}

fn real_exec(cmd: &str, args: &[&str]) -> ExecResult {
    let run = system_run(cmd, args);
    ExecResult { code: run.code, out: run.out, err: run.err }
}

fn parent_pid() -> Option<i64> {
    #[cfg(unix)]
    {
        Some(unsafe { libc::getppid() } as i64)
    }
    #[cfg(not(unix))]
    {
        None
    }
}

fn kill_report(args: &Args, printer: &Printer, deps: &RamDeps) -> Result<i32, String> {
    let wanted = args.opt("kill").and_then(|raw| raw.trim().parse::<f64>().ok()).filter(|pid| pid.is_finite() && *pid > 0.0);
    let Some(pid) = wanted else { return Err("--kill requires a positive PID".to_string()) };
    let options = KillOptions { confirm: args.flag("confirm"), force: args.flag("force"), sigkill: args.flag("sigkill") };
    let result: KillResult = if pid.fract() != 0.0 {
        KillResult { ok: false, reason: Some("process not found".to_string()), ..KillResult::default() }
    } else {
        kill_process(pid as i64, &options, deps)
    };
    if args.flag("json") {
        emit(&result);
        return Ok(if result.ok { 0 } else { 1 });
    }
    if result.ok {
        printer.say(&format!("Sent {} to {}", if options.sigkill { "SIGKILL" } else { "SIGTERM" }, pid as i64));
        printer.say(&format!("Estimated reclaimable: {}", bytes_of(result.reclaimable.unwrap_or(0))));
        printer.say(&format!("Measured change: {}", bytes_of(result.reclaimed.unwrap_or(0))));
    } else {
        eprintln!("✖ Refused: {}", result.reason.clone().unwrap_or_default());
        if let Some(reclaimable) = result.reclaimable {
            printer.say(&format!("Estimated reclaimable: {}", bytes_of(reclaimable)));
        }
    }
    Ok(if result.ok { 0 } else { 1 })
}

fn print_list(args: &Args, printer: &Printer, list: Vec<ProcessInfo>) {
    let filter = args.opt("filter").map(str::to_lowercase);
    let key = args.opt("sort").unwrap_or("mem");
    let kept: Vec<ProcessInfo> = match &filter {
        Some(needle) => list.into_iter().filter(|p| p.name.to_lowercase().contains(needle) || p.command.to_lowercase().contains(needle)).collect(),
        None => list,
    };
    printer.say("  PID    NAME                 CATEGORY   CPU    MEM       COMMAND");
    for p in sort_processes(kept, key) {
        printer.say(&format!(
            "  {}  {} {} {}  {}  {}",
            pad_start(&p.pid.to_string(), 6),
            pad_end(&p.name, 20),
            pad_end(&p.category, 9),
            js_fixed_pad(p.cpu, 5),
            pad_start(&bytes_of(p.mem), 8),
            p.command
        ));
    }
}

fn print_summary(printer: &Printer, mem: &MemoryInfo, list: &[ProcessInfo]) {
    printer.say("Memory:");
    printer.say(&format!("  Total:      {}", bytes_of(mem.total)));
    printer.say(&format!("  Used:       {}", bytes_of(mem.used)));
    printer.say(&format!("  Available:  {}", bytes_of(mem.available)));
    printer.say(&format!("  Free:       {}", bytes_of(mem.free)));
    printer.say(&format!("  Compressed: {}", bytes_of(mem.compressed)));
    printer.say(&format!("  Swap:       {} / {}", bytes_of(mem.swap_used), bytes_of(mem.swap_total)));
    printer.say(&format!("  Pressure:   {}% ({})", mem.pressure_percent, mem.pressure));
    printer.say("");
    printer.say("Top processes by resident memory:");
    for p in list.iter().take(10) {
        printer.say(&format!(
            "  {} {}  {} {}  {}  {}",
            pad_end(&p.category, 9),
            pad_start(&p.pid.to_string(), 6),
            pad_end(&p.name, 20),
            pad_start(&bytes_of(p.mem), 8),
            js_fixed_pad(p.cpu, 5),
            p.command
        ));
    }
    printer.say("");
    printer.say("Free RAM near zero is normal on macOS; memory pressure and available memory matter more.");
}

pub fn run_ram(args: &Args, printer: &Printer) -> Result<i32, String> {
    let json = args.flag("json");
    let quiet_printer = Printer::new(args.flag("quiet") || json);
    let kill = |pid: i64, signal: &str| system_kill(pid, signal);
    let deps = RamDeps {
        exec: &real_exec,
        kill: &kill,
        own_pid: std::process::id() as i64,
        parent_pid: parent_pid(),
        settle: Duration::from_millis(200),
    };
    if args.flag("kill") {
        return kill_report(args, &quiet_printer, &deps);
    }
    let mem = memory_info(&deps);
    let list = processes(&deps);
    if json {
        let body = serde_json::to_string_pretty(&Snapshot { memory: &mem, processes: &list }).unwrap_or_default();
        write_out(&format!("{body}\n"));
        return Ok(0);
    }
    if args.flag("list") {
        print_list(args, printer, list);
        return Ok(0);
    }
    print_summary(printer, &mem, &list);
    Ok(0)
}
