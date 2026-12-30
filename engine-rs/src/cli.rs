use crate::apply::{Options, apply};
use crate::cli_ignore::run_ignore;
use crate::cli_ram::run_ram;
use crate::cli_simulators::run_simulators;
use crate::cli_system::{rule_add, run_awdl, run_net, run_power};
use crate::doctor::run_doctor;
use crate::mcp::server::serve_mcp;
use crate::render::{Printer, bytes_of, print_apply, print_scan, write_out};
use crate::rules::{load_rules, scope_defect, user_rules_path};
use crate::scan::{ScanOptions, scan};
use crate::space::adjust_scan_accounting;
use crate::types::*;
use crate::util::{Ctx, exists, resolve};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, IsTerminal, Write};

const GLOBAL_FLAGS: [&str; 5] = ["json", "quiet", "yes", "help", "version"];

fn command_flags(command: &str) -> &'static [&'static str] {
    match command {
        "apply" => &["only-file"],
        "net" => &["advanced", "flush-dns", "reset-dns", "renew-dhcp", "clear-arp", "reset-mtu", "flush-routing", "dry-run", "force", "print-privilege"],
        "awdl" => &["on", "off", "print-privilege"],
        "power" => &["low-power-mode", "print-privilege"],
        "simulators" => &["delete-unavailable", "confirm"],
        "ram" => &["list", "kill", "confirm", "force", "sigkill", "filter", "sort"],
        "apps" => &["uninstall", "uninstall-related", "app", "related-file", "confirm", "purge", "bundle-only", "trash-dir"],
        "largefiles" => &["min-size", "limit", "delete", "confirm", "trash-dir"],
        _ => &[],
    }
}

pub fn version() -> String {
    let manifest: serde_json::Value = serde_json::from_str(include_str!("../../package.json")).unwrap_or_default();
    manifest["version"].as_str().unwrap_or("0.0.0").to_string()
}

fn help() -> String {
    format!(
        "dustless {} — dọn cache máy dev, không xóa mù

  dustless scan                 quét chéo, in ra những gì có thể dọn
  dustless apply                xóa GREEN, hỏi từng mục YELLOW
  dustless apply --only-file <selection.json>  chỉ xóa đúng các path trong mảng JSON này
  dustless rule list|show|add|validate
  dustless ignore add|remove <rule-id> <path> | list  luôn bỏ qua một mục khi quét và xóa
  dustless mcp                 chạy MCP server trên stdio (cho AI agent)
  dustless doctor               chẩn đoán môi trường
  dustless net                  flush DNS cache; --reset-dns v.v. là nâng cao, từng lệnh một
  dustless net --print-privilege   in quy tắc sudo giới hạn cho thao tác nâng cao (không cần root)
  dustless awdl [--json]        trạng thái AWDL (AirDrop); --off | --on để tắt/bật
  dustless power [--json]       trạng thái pin và Low Power Mode
  dustless power --low-power-mode on|off  đổi Low Power Mode trên pin (cần quyền giới hạn)
  dustless power --print-privilege  in quy tắc sudo giới hạn cho Low Power Mode
  dustless simulators [--json]  liệt kê simulator iOS/watchOS/tvOS/visionOS mất runtime (không dùng được)
  dustless simulators --delete-unavailable --confirm [--json]  xóa chúng bằng xcrun simctl; từ chối khi Simulator đang chạy
  dustless ram [--list]         quản lý bộ nhớ (chỉ xem, không tự động hành động)
  dustless apps [--json]        liệt kê ứng dụng .app
  dustless apps --uninstall <path> --confirm [--purge] [--related-file <json>] [--json]  gỡ ứng dụng (di chuyển đến Thùng rác)
  dustless apps --uninstall-related <bundle id> --app <path> --related-file <json> --confirm [--purge]  dọn dữ liệu còn sót sau gỡ một phần
  dustless largefiles [--json] [--min-size 200mb] [--limit 50]  liệt kê tệp lớn nhất trong thư mục home
  dustless largefiles --delete <path> --confirm [--json]  chuyển một tệp sang Thùng rác (không xóa vĩnh viễn; từ chối danh sách đỏ)
  dustless version | help

Cờ chung: --json (máy đọc) --quiet (ít chữ, không giấu lỗi) --yes (không hỏi)",
        version()
    )
}

pub struct Args {
    argv: Vec<String>,
}

impl Args {
    pub fn new(argv: Vec<String>) -> Args {
        Args { argv }
    }

    pub fn positional(&self) -> Vec<&str> {
        self.argv.iter().filter(|arg| !arg.starts_with("--")).map(String::as_str).collect()
    }

    pub fn flag(&self, name: &str) -> bool {
        self.argv.iter().any(|arg| arg.strip_prefix("--") == Some(name))
    }

    pub fn opt(&self, name: &str) -> Option<&str> {
        let at = self.argv.iter().position(|arg| arg.strip_prefix("--") == Some(name))?;
        self.argv.get(at + 1).map(String::as_str).filter(|value| !value.starts_with("--"))
    }

    fn unknown_flag(&self, command: &str) -> Option<&str> {
        let allowed = command_flags(command);
        self.argv
            .iter()
            .filter(|token| token.starts_with("--"))
            .find(|token| {
                let name = &token[2..];
                !GLOBAL_FLAGS.contains(&name) && !allowed.contains(&name)
            })
            .map(String::as_str)
    }
}

fn fail(args: &Args, printer: &Printer, message: &str) -> i32 {
    if args.flag("json") {
        write_out(&format!("{}\n", serde_json::json!({ "error": message })));
    } else {
        eprintln!("{}", printer_red(printer, &format!("✖ {message}")));
    }
    1
}

fn printer_red(printer: &Printer, text: &str) -> String {
    printer.paint("31", text)
}

pub fn run(argv: Vec<String>) -> i32 {
    let args = Args::new(argv);
    let printer = Printer::new(args.flag("quiet"));
    match dispatch(&args, &printer) {
        Ok(code) => code,
        Err(message) => fail(&args, &printer, &message),
    }
}

fn print_version(args: &Args) {
    if args.flag("json") {
        write_out(&format!("{}\n", serde_json::json!({ "version": version() })));
    } else {
        write_out(&format!("{}\n", version()));
    }
}

fn dispatch(args: &Args, printer: &Printer) -> Result<i32, String> {
    if args.flag("version") {
        print_version(args);
        return Ok(0);
    }
    if args.flag("help") {
        write_out(&format!("{}\n", help()));
        return Ok(0);
    }
    let positional = args.positional();
    let command = positional.first().copied().unwrap_or("help");
    if let Some(unknown) = args.unknown_flag(command) {
        return Err(format!("unknown flag {unknown} for {command} — chạy `dustless help`"));
    }
    let ctx = Ctx::from_env();
    match command {
        "scan" => run_scan(&ctx, args, printer),
        "apply" => run_apply(&ctx, args, printer),
        "apps" => run_storage(&ctx, args, printer, true),
        "largefiles" => run_storage(&ctx, args, printer, false),
        "rule" => run_rule(&ctx, args, printer, positional.get(1).copied().unwrap_or(""), &positional[positional.len().min(2)..]),
        "ignore" => run_ignore(&ctx, args, printer, positional.get(1).copied().unwrap_or(""), &positional[positional.len().min(2)..]),
        "doctor" => run_doctor(&ctx, args.flag("json"), printer, &version()),
        "net" => run_net(args, printer),
        "awdl" => run_awdl(args, printer),
        "power" => run_power(args, printer),
        "simulators" => run_simulators(&ctx, args, printer),
        "ram" => run_ram(args, printer),
        "mcp" => Ok(serve_mcp(&ctx)),
        "version" => {
            print_version(args);
            Ok(0)
        }
        "help" => {
            write_out(&format!("{}\n", help()));
            Ok(0)
        }
        other => Err(format!("lệnh không hợp lệ \"{other}\" — chạy `dustless help`")),
    }
}

pub fn emit<T: serde::Serialize>(value: &T) {
    write_out(&format!("{}\n", serde_json::to_string(value).unwrap_or_else(|_| "null".to_string())));
}

fn print_scan_report(args: &Args, printer: &Printer, report: &ScanReport) {
    if args.flag("json") {
        emit(report);
    } else {
        print_scan(printer, report);
    }
}

fn print_apply_report(args: &Args, printer: &Printer, report: &ApplyReport) {
    if args.flag("json") {
        emit(report);
    } else {
        print_apply(printer, report);
    }
}

fn run_storage(ctx: &Ctx, args: &Args, printer: &Printer, apps: bool) -> Result<i32, String> {
    if !cfg!(target_os = "macos") {
        return Err("apps và largefiles chỉ chạy trên macOS trong engine Rust".to_string());
    }
    if apps { crate::cli_storage::run_apps(ctx, args, printer) } else { crate::cli_storage::run_largefiles(ctx, args, printer) }
}

fn run_scan(ctx: &Ctx, args: &Args, printer: &Printer) -> Result<i32, String> {
    let report = adjust_scan_accounting(scan(ctx, &ScanOptions::default())?);
    print_scan_report(args, printer, &report);
    Ok(0)
}

fn read_selection(args: &Args) -> Result<Option<HashSet<String>>, String> {
    if !args.flag("only-file") {
        return Ok(None);
    }
    let file = args
        .opt("only-file")
        .ok_or_else(|| "cần một giá trị cho --only-file — dustless apply --only-file <selection.json>".to_string())?;
    let text = std::fs::read_to_string(file).map_err(|err| format!("--only-file: không đọc được danh sách path từ \"{file}\": {err}"))?;
    let parsed: serde_json::Value =
        serde_json::from_str(&text).map_err(|err| format!("--only-file: không đọc được danh sách path từ \"{file}\": {err}"))?;
    let bad = || format!("--only-file: \"{file}\" phải là một mảng JSON các path tuyệt đối");
    let serde_json::Value::Array(items) = parsed else { return Err(bad()) };
    let mut set = HashSet::new();
    for item in items {
        match item {
            serde_json::Value::String(path) => {
                set.insert(resolve(&path));
            }
            _ => return Err(bad()),
        }
    }
    Ok(Some(set))
}

fn idle_apply() -> ApplyReport {
    ApplyReport { schema_version: SCHEMA_VERSION, outcomes: Vec::new(), deleted_bytes: 0, freed: 0, free_before: 0, free_after: 0, elapsed_ms: 0 }
}

fn ask(question: &str) -> bool {
    write_out(question);
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return false;
    }
    line.trim_start().to_lowercase().starts_with('y')
}

fn interactive(args: &Args) -> bool {
    std::io::stdin().is_terminal() && !args.flag("json")
}

fn confirm_summary(args: &Args, printer: &Printer, findings: &[&Finding], blocked: u64) -> bool {
    if args.flag("json") {
        return false;
    }
    let sum = |tier: Tier| -> (usize, u64) {
        let picked: Vec<&&Finding> = findings.iter().filter(|f| f.tier == tier).collect();
        (picked.len(), picked.iter().map(|f| f.bytes).sum())
    };
    let (green, green_bytes) = sum(Tier::Green);
    let (yellow, yellow_bytes) = sum(Tier::Yellow);
    let total: u64 = findings.iter().map(|f| f.bytes).sum();
    printer.say(&format!(
        "\n{} {} mục tự động ({})\n{}  {} mục ({})\n{}   {}",
        printer.bold("Sẽ xóa"),
        green,
        bytes_of(green_bytes),
        printer.bold("Sẽ hỏi"),
        yellow,
        bytes_of(yellow_bytes),
        printer.bold("Tổng"),
        bytes_of(total)
    ));
    if blocked > 0 {
        printer.say(&printer.dim(&format!("⛔ {blocked} mục bị chặn, không thể xóa dù bạn xác nhận")));
    }
    if !interactive(args) {
        return false;
    }
    ask("\nXóa? [y/N] ")
}

fn tier_choices(report: &ScanReport) -> HashMap<String, String> {
    let mut choices: HashMap<String, String> = HashMap::new();
    for finding in &report.findings {
        if finding.blocked || finding.tier == Tier::Red {
            continue;
        }
        if finding.tier == Tier::Yellow {
            choices.insert(finding.rule_id.clone(), "yellow".to_string());
        } else {
            choices.entry(finding.rule_id.clone()).or_insert_with(|| "green".to_string());
        }
    }
    choices
}

fn run_apply(ctx: &Ctx, args: &Args, printer: &Printer) -> Result<i32, String> {
    let only = read_selection(args)?;
    let report = adjust_scan_accounting(scan(ctx, &ScanOptions::default())?);
    if !args.flag("json") {
        print_scan(printer, &report);
    }
    let deletable: Vec<&Finding> = report.findings.iter().filter(|f| !f.blocked && f.tier != Tier::Red).collect();
    if deletable.is_empty() {
        print_apply_report(args, printer, &idle_apply());
        if !args.flag("json") {
            printer.say("Không có mục nào đủ điều kiện xóa.");
        }
        return Ok(0);
    }
    let selected: Vec<&Finding> = match &only {
        Some(set) => deletable.iter().copied().filter(|f| set.contains(&resolve(&f.path))).collect(),
        None => deletable,
    };
    if !args.flag("yes") && !confirm_summary(args, printer, &selected, report.totals.blocked.count) {
        print_apply_report(args, printer, &idle_apply());
        if !args.flag("json") {
            printer.say("Đã hủy. Không có gì bị xóa.");
        }
        return Ok(0);
    }
    let assume_yes = args.flag("yes");
    let prompt = |finding: &Finding| -> bool {
        if assume_yes {
            return true;
        }
        if !interactive(args) {
            return false;
        }
        ask(&format!("\n{} xóa {} ở {}? [y/N] ", printer.badge(finding.tier), bytes_of(finding.bytes), finding.path))
    };
    let options = Options { tiers: Some(tier_choices(&report)), assume_yes, on_prompt: Some(&prompt), only, before_delete: None };
    let result = apply(ctx, &report, &options)?;
    print_apply_report(args, printer, &result);
    Ok(if result.outcomes.iter().any(|o| o.status == ApplyStatus::Failed) { 1 } else { 0 })
}

fn run_rule(ctx: &Ctx, args: &Args, printer: &Printer, sub: &str, rest: &[&str]) -> Result<i32, String> {
    match sub {
        "list" => {
            let rules = load_rules(ctx, None)?;
            if args.flag("json") {
                emit(&rules);
                return Ok(0);
            }
            for rule in &rules {
                printer.say(&format!("{} {:<26} {}", printer.badge(rule.tier), rule.id, rule.desc));
            }
            printer.say(&format!("\n{} rule · nguồn: {}", rules.len(), rules_source(ctx)));
            Ok(0)
        }
        "show" => {
            let wanted = rest.first().copied().unwrap_or("");
            let rules = load_rules(ctx, None)?;
            let found = rules.iter().find(|rule| rule.id == wanted).ok_or_else(|| format!("không có rule \"{wanted}\""))?;
            write_out(&format!("{}\n", serde_json::to_string_pretty(found).unwrap_or_default()));
            Ok(0)
        }
        "validate" => {
            let file = rest.first().copied();
            let rules = load_rules(ctx, file)?;
            let refused: Vec<String> = rules
                .iter()
                .filter_map(|rule| {
                    let paths = serde_json::to_value(&rule.paths).ok()?;
                    scope_defect(ctx, Some(&paths)).map(|problem| format!("{}: {problem}", rule.id))
                })
                .collect();
            if !refused.is_empty() {
                let source = file.map(str::to_string).unwrap_or_else(|| rules_source(ctx));
                return Err(format!("{source}: rule không hợp lệ\n  - {}", refused.join("\n  - ")));
            }
            if args.flag("json") {
                write_out(&format!("{}\n", serde_json::json!({ "ok": true, "rules": rules.len() })));
                return Ok(0);
            }
            printer.say(&format!("OK — {} rule hợp lệ", rules.len()));
            for rule in &rules {
                printer.say(&format!("  {:<26} {}", rule.id, rule.recovery_label.as_deref().unwrap_or("—")));
            }
            Ok(0)
        }
        "add" => rule_add(ctx, printer, rest),
        other => Err(format!("rule: lệnh con không hợp lệ \"{other}\"")),
    }
}

fn rules_source(ctx: &Ctx) -> String {
    if exists(&user_rules_path(ctx)) { user_rules_path(ctx) } else { "default-rules.yaml".to_string() }
}
