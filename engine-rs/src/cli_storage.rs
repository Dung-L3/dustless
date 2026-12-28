use crate::apps::{AppInfo, home_app_dirs, list_apps};
use crate::cli::{Args, emit};
use crate::largefiles::{DEFAULT_MIN_SIZE, DeleteOptions, delete_large_file, find_large_files};
use crate::render::{Printer, bytes_of, describe_reason, pad_start, write_out};
use crate::uninstall::{Options, Report, Status, uninstall, uninstall_related};
use crate::util::{Ctx, SEP, resolve};
use regex_lite::Regex;

const UNINSTALL_USAGE: &str = "dustless apps --uninstall <đường dẫn .app> --confirm";
const RELATED_USAGE: &str = "dustless apps --uninstall-related <bundle id> --app <đường dẫn .app> --related-file <json> --confirm";

fn required(args: &Args, name: &str, usage: &str) -> Result<String, String> {
    args.opt(name).map(str::to_string).ok_or_else(|| format!("cần một giá trị cho --{name} — {usage}"))
}

fn pad_end(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width { text.to_string() } else { format!("{text}{}", " ".repeat(width - len)) }
}

fn app_dirs(ctx: &Ctx) -> Option<Vec<String>> {
    if std::env::var("DUSTLESS_UI_TESTING").as_deref() == Ok("1") { Some(home_app_dirs(&ctx.home)) } else { None }
}

fn print_uninstall(args: &Args, printer: &Printer, report: &Report) -> i32 {
    let code = i32::from(report.summary.failed > 0);
    if args.flag("json") {
        emit(report);
        return code;
    }
    for outcome in &report.outcomes {
        let mark = match outcome.status {
            Status::Trashed => printer.paint("32", "🗑"),
            Status::Purged => printer.paint("31", "🔥"),
            Status::Skipped => printer.paint("33", "⊘"),
            Status::Failed => printer.paint("31", "✖"),
        };
        printer.say(&format!("{mark} {}  {}", pad_start(&bytes_of(outcome.bytes), 9), outcome.path));
        if let Some(detail) = &outcome.detail {
            printer.say(&format!("  {}", printer.dim(&describe_reason(detail))));
        }
    }
    let summary = report.summary;
    printer.say(&format!(
        "\n{}  {}  {}  {} · {}",
        printer.paint("32", &format!("🗑 {}", summary.trashed)),
        printer.paint("31", &format!("🔥 {}", summary.purged)),
        printer.paint("33", &format!("⊘ {}", summary.skipped)),
        printer.paint("31", &format!("✖ {}", summary.failed)),
        printer.bold(&format!("tổng {}", bytes_of(summary.total_bytes)))
    ));
    code
}

fn related_file(args: &Args) -> Result<Option<Vec<String>>, String> {
    let Some(file) = args.opt("related-file") else { return Ok(None) };
    let text = std::fs::read_to_string(file).map_err(|err| format!("{}: {err}, open '{file}'", crate::util::errno_code(&err)))?;
    let parsed: serde_json::Value = serde_json::from_str(&text).map_err(|err| err.to_string())?;
    let bad = || "--related-file phải là một mảng JSON các đường dẫn".to_string();
    let serde_json::Value::Array(items) = parsed else { return Err(bad()) };
    items.into_iter().map(|item| item.as_str().map(str::to_string).ok_or_else(bad)).collect::<Result<Vec<_>, _>>().map(Some)
}

fn print_apps(printer: &Printer, ctx: &Ctx, apps: &[AppInfo]) {
    if apps.is_empty() {
        printer.say(&printer.dim("Không tìm thấy ứng dụng .app nào."));
        return;
    }
    printer.say(&printer.bold(&format!("\n{} ứng dụng", apps.len())));
    for app in apps {
        printer.say(&format!(
            "{} {}  {}  {}",
            printer.paint("36", &pad_end(&app.name, 30)),
            pad_start(&bytes_of(app.bytes), 9),
            printer.dim(&app.bundle_id),
            app.path
        ));
        if !app.related_paths.is_empty() {
            let shown: Vec<String> = app.related_paths.iter().map(|path| printer.dim(&path.replacen(&ctx.home, "~", 1))).collect();
            printer.say(&format!("  {} {}", printer.dim("← dư:"), shown.join(", ")));
        }
    }
}

pub fn run_apps(ctx: &Ctx, args: &Args, printer: &Printer) -> Result<i32, String> {
    let dirs = app_dirs(ctx);
    let mut opts = Options::new("");
    opts.confirm = args.flag("confirm");
    opts.purge = args.flag("purge");
    opts.trash_dir = args.opt("trash-dir").map(str::to_string);
    opts.app_dirs = dirs.clone();

    if args.flag("uninstall-related") {
        opts.bundle_id = Some(required(args, "uninstall-related", RELATED_USAGE)?);
        opts.app_path = required(args, "app", RELATED_USAGE)?;
        opts.related_paths = related_file(args)?.ok_or_else(|| "--uninstall-related cần --related-file <json>".to_string())?;
        return Ok(print_uninstall(args, printer, &uninstall_related(ctx, &opts)));
    }

    if args.flag("uninstall") {
        let wanted = required(args, "uninstall", UNINSTALL_USAGE)?;
        let apps = list_apps(&ctx.home, dirs.as_deref());
        let Some(target) = apps.iter().find(|app| app.path == wanted || resolve(&app.path) == resolve(&wanted)) else {
            if args.flag("json") {
                write_out(&format!("{}\n", serde_json::json!({ "error": "app not found in inventory", "path": wanted })));
            } else {
                eprintln!("{}", printer.paint("31", &format!("✖ ứng dụng không có trong danh sách: {wanted}")));
            }
            return Ok(1);
        };
        let selected = related_file(args)?;
        opts.app_path = target.path.clone();
        opts.related_paths = if args.flag("bundle-only") { Vec::new() } else { selected.unwrap_or_else(|| target.related_paths.clone()) };
        return Ok(print_uninstall(args, printer, &uninstall(ctx, &opts)));
    }

    let apps = list_apps(&ctx.home, dirs.as_deref());
    if args.flag("json") {
        emit(&apps);
    } else {
        print_apps(printer, ctx, &apps);
    }
    Ok(0)
}

fn size_opt(raw: &str) -> Option<u64> {
    let pattern = Regex::new(r"(?i)^(\d+(?:\.\d+)?)\s*([bkmgt])?(?:i?b)?$").ok()?;
    let caps = pattern.captures(raw.trim())?;
    let unit = match caps.get(2).map(|m| m.as_str().to_lowercase()).as_deref() {
        Some("k") => 1024f64,
        Some("m") => 1024f64.powi(2),
        Some("g") => 1024f64.powi(3),
        Some("t") => 1024f64.powi(4),
        _ => 1.0,
    };
    let value: f64 = caps[1].parse().ok()?;
    Some((value * unit + 0.5).floor() as u64)
}

fn iso_date(mtime_ms: f64) -> String {
    let days = (mtime_ms / 86_400_000.0).floor() as i64;
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let doe = shifted.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn run_largefiles(ctx: &Ctx, args: &Args, printer: &Printer) -> Result<i32, String> {
    let raw_min = if args.flag("min-size") { Some(required(args, "min-size", "dùng 200mb, 1gb hoặc số byte")?) } else { None };
    let min_size = raw_min.as_deref().map(size_opt);
    if let (Some(raw), Some(None)) = (&raw_min, min_size) {
        if args.flag("json") {
            write_out(&format!("{}\n", serde_json::json!({ "error": "invalid --min-size", "value": raw })));
        } else {
            eprintln!("{}", printer.paint("31", &format!("✖ --min-size không hợp lệ: \"{raw}\" (dùng 200mb, 1gb hoặc số byte)")));
        }
        return Ok(1);
    }
    let min_size = min_size.flatten();
    let limit_value = if args.flag("limit") { Some(required(args, "limit", "số lớn nhất cần in")?) } else { None };
    let limit = limit_value.as_deref().and_then(|text| text.trim().parse::<f64>().ok()).filter(|n| n.fract() == 0.0 && *n > 0.0).map(|n| n as usize);

    if args.flag("delete") {
        let path = required(args, "delete", "dustless largefiles --delete <đường dẫn> --confirm")?;
        let options = DeleteOptions { path, roots: None, confirm: args.flag("confirm"), trash_dir: args.opt("trash-dir").map(str::to_string), before_delete: None };
        return Ok(print_uninstall(args, printer, &delete_large_file(ctx, &options)?));
    }

    if !args.flag("json") {
        printer.say(&printer.dim("Đang duyệt thư mục home…"));
    }
    let started = std::time::Instant::now();
    let files = find_large_files(ctx, None, min_size, limit)?;
    if args.flag("json") {
        emit(&files);
        return Ok(0);
    }
    if files.is_empty() {
        printer.say(&printer.dim(&format!("Không có tệp nào lớn hơn {} trong thư mục home.", bytes_of(min_size.unwrap_or(DEFAULT_MIN_SIZE)))));
        return Ok(0);
    }
    printer.say(&printer.bold(&format!("\n{} tệp lớn nhất · quét trong {}ms", files.len(), started.elapsed().as_millis())));
    for file in &files {
        let name = file.path.rsplit(SEP).next().unwrap_or("");
        printer.say(&format!(
            "{} {}  {}  {}",
            printer.paint("36", &pad_end(name, 30)),
            pad_start(&bytes_of(file.size), 9),
            printer.dim(&iso_date(file.mtime)),
            file.path
        ));
    }
    Ok(0)
}
