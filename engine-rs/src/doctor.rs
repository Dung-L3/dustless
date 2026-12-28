use crate::hygiene::{HygieneReport, inspect_system};
use crate::render::{Printer, bytes_of, pad_end, write_out};
use crate::rules::{config_dir, load_rules};
use crate::space::{free_space, total_bytes};
use crate::util::{Ctx, PLATFORM, errno_code, is_not_found};
use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};

pub const KEY_PATHS: [&str; 5] = ["~/.config/dustless", "~/.gradle/caches", "~/.npm/_cacache", "~/Library/Caches", "~/Library/Mail"];

struct Pairs(Vec<(String, String)>);

impl Serialize for Pairs {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in &self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    platform: &'static str,
    home: String,
    config_dir: String,
    rules: usize,
    total: u64,
    free: u64,
    paths: Pairs,
    hygiene: HygieneReport,
}

fn probe(ctx: &Ctx, printer: &Printer, path: &str) -> String {
    let full = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\') => format!("{}{rest}", ctx.home),
        _ => path.to_string(),
    };
    match std::fs::read_dir(&full) {
        Ok(_) => printer.paint("32", "đọc được"),
        Err(err) if is_not_found(&err) => printer.dim("không có"),
        Err(err) => printer.paint("31", &errno_code(&err)),
    }
}

pub fn run_doctor(ctx: &Ctx, json: bool, printer: &Printer, version: &str) -> Result<i32, String> {
    let total = total_bytes(&ctx.home).ok_or_else(|| format!("không đọc được dung lượng của {}", ctx.home))?;
    let rules = load_rules(ctx, None)?.len();
    let report = Report {
        platform: PLATFORM,
        home: ctx.home.clone(),
        config_dir: config_dir(ctx),
        rules,
        total,
        free: free_space(&ctx.home),
        paths: Pairs(KEY_PATHS.iter().map(|p| (p.to_string(), probe(ctx, printer, p))).collect()),
        hygiene: inspect_system(ctx),
    };
    let mail = report.paths.0.iter().find(|(key, _)| key == "~/Library/Mail").map(|(_, state)| state.as_str()).unwrap_or("");
    let missing_fda = mail.contains("EPERM") || mail.contains("EACCES");
    let code = if missing_fda { 1 } else { 0 };
    if json {
        write_out(&format!("{}\n", serde_json::to_string_pretty(&report).unwrap_or_default()));
        return Ok(code);
    }
    printer.say(&printer.bold(&format!("\ndustless doctor {version}")));
    let rows = [
        ("platform", report.platform.to_string()),
        ("home", report.home.clone()),
        ("configDir", report.config_dir.clone()),
        ("rules", report.rules.to_string()),
        ("total", bytes_of(report.total)),
        ("free", bytes_of(report.free)),
    ];
    for (key, value) in rows {
        printer.say(&format!("  {} {value}", printer.dim(&pad_end(key, 10))));
    }
    printer.say(&printer.bold("\n  đọc được các path"));
    for (path, state) in &report.paths.0 {
        printer.say(&format!("  {} {state}", printer.dim(&pad_end(path, 26))));
    }
    if missing_fda {
        eprintln!("{}", printer.paint("31", "✖ thiếu Full Disk Access — cấp trong System Settings › Privacy & Security › Full Disk Access"));
    } else {
        printer.say(&printer.paint("32", "✔ không thấy dấu hiệu thiếu Full Disk Access"));
    }
    let hygiene = &report.hygiene;
    let stale: Vec<_> = hygiene.items.iter().filter(|item| item.severity == "warn").collect();
    printer.say(&printer.bold(&format!("\n  vệ sinh hệ thống  {} khởi động · {} toolchain", hygiene.startup_count, hygiene.toolchain_count)));
    for item in stale.iter().take(8) {
        let label = pad_end(&format!("{}/{}", item.kind, item.label), 34);
        printer.say(&format!("  {} {} {}", printer.paint("33", "!"), printer.dim(&label), item.detail));
    }
    if stale.len() > 8 {
        printer.say(&printer.dim(&format!("  … và {} mục nữa, xem --json", stale.len() - 8)));
    }
    if hygiene.items.is_empty() {
        printer.say(&printer.dim("  không có mục nào đáng ngờ"));
    }
    Ok(code)
}
