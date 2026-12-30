use crate::types::*;
use crate::util::js_fixed;
use std::io::{IsTerminal, Write};

pub fn write_out(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

pub struct Printer {
    pub quiet: bool,
    color: bool,
}

impl Printer {
    pub fn new(quiet: bool) -> Printer {
        Printer { quiet, color: std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").map(|v| v.is_empty()).unwrap_or(true) }
    }

    pub fn paint(&self, hue: &str, text: &str) -> String {
        if self.color { format!("\x1b[{hue}m{text}\x1b[0m") } else { text.to_string() }
    }

    pub fn bold(&self, text: &str) -> String {
        self.paint("1", text)
    }

    pub fn dim(&self, text: &str) -> String {
        self.paint("2", text)
    }

    pub fn say(&self, line: &str) {
        if !self.quiet {
            write_out(&format!("{line}\n"));
        }
    }

    pub fn badge(&self, tier: Tier) -> String {
        self.paint(hue(tier), &format!("{} {}", icon(tier), tier.name().to_uppercase()))
    }
}

pub fn icon(tier: Tier) -> &'static str {
    match tier {
        Tier::Green => "🟢",
        Tier::Yellow => "🟡",
        Tier::Red => "🔴",
        Tier::Blocked => "⛔",
    }
}

pub fn hue(tier: Tier) -> &'static str {
    match tier {
        Tier::Green => "32",
        Tier::Yellow => "33",
        Tier::Red => "31",
        Tier::Blocked => "35",
    }
}

pub fn bytes_of(n: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{} {}", n, units[0]) } else { format!("{} {}", js_fixed(value, 1), units[unit]) }
}

pub fn pad_start(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width { text.to_string() } else { format!("{}{}", " ".repeat(width - len), text) }
}

pub fn js_fixed_pad(value: f64, width: usize) -> String {
    pad_start(&js_fixed(value, 1), width)
}

pub fn pad_end(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width { text.to_string() } else { format!("{}{}", text, " ".repeat(width - len)) }
}

fn template(code: &str) -> Option<&'static str> {
    Some(match code {
        "min_age" | "stale_days" => "mới {age} ngày, rule yêu cầu ≥ {min} ngày",
        "verify_failed" => "KHÔNG XÓA: {cause}",
        "busy_process" => "{names} đang chạy, bỏ qua để tránh hỏng tiến trình đang dùng",
        "listing_unavailable" => "không liệt kê được tiến trình đang chạy, bỏ qua để tránh hỏng tiến trình đang dùng",
        "not_determinable" => "không xác định được tiến trình {names} đang chạy, bỏ qua để tránh hỏng tiến trình đang dùng",
        "revalidate_age" => "bỏ qua: cây cache đã bị chạm sau lúc quét (mới {age} ngày, rule yêu cầu ≥ {min} ngày)",
        "revalidate_verify" => "bỏ qua: {cause}",
        "not_selected" => "không được chọn: ngoài danh sách --only-file",
        "ignored" => "bỏ qua: nằm trong danh sách bỏ qua của bạn",
        "needs_confirmation" => "cần xác nhận, chạy lại với --yes",
        "declined" => "người dùng từ chối",
        "missing" | "not_found" => "bỏ qua: đường dẫn không còn tồn tại",
        "red_list" => "từ chối: nằm trong danh sách đỏ",
        "home" => "từ chối: là HOME hoặc thư mục cha của HOME",
        "root" => "từ chối: filesystem root",
        "protected" => "từ chối: là HOME, thư mục cha của HOME hoặc gốc hệ thống",
        "symlink" => "từ chối: đường dẫn đi qua liên kết tượng trưng",
        "unresolvable" => "từ chối: không xác minh được đường dẫn thực",
        "changed" => "từ chối: đường dẫn thay đổi trong lúc chờ xoá",
        "io_error" => "{code}: {message}",
        "outside_roots" => "ngoài các thư mục đã quét",
        "not_executable" => "không phải tệp thực thi",
        "not_a_regular_file" => "không phải tệp thường",
        "engine_unavailable" => "không chạy được engine",
        "confirm_required" => "cần xác nhận",
        "not_an_app" => "không phải gói .app",
        "system_app" => "từ chối: ứng dụng hệ thống",
        "not_allowed_dir" => "từ chối: ứng dụng không nằm trong thư mục được phép",
        "denied_path" => "từ chối: đường dẫn bị chặn",
        "no_bundle_id" => "không đọc được bundle id",
        "bad_bundle_id" => "bundle id \"{id}\" không hợp lệ",
        "leftover_escapes_home" => "từ chối: đường dẫn file liên quan ra ngoài HOME",
        "not_a_leftover" => "từ chối: không phải file liên quan hợp lệ của ứng dụng này",
        "target_changed" => "từ chối: ứng dụng đã thay đổi hoặc đã được cài lại; hãy bắt đầu lại",
        "moved_to_trash" => "đã chuyển vào {path}",
        "purged" => "đã xoá vĩnh viễn",
        _ => return None,
    })
}

pub fn describe_reason(reason: &Reason) -> String {
    let text = template(&reason.code).unwrap_or(&reason.code);
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let tail = &rest[open + 1..];
        match tail.find('}') {
            Some(close) => {
                let key = &tail[..close];
                out.push_str(reason.params.as_ref().and_then(|p| p.get(key)).map(String::as_str).unwrap_or(""));
                rest = &tail[close + 1..];
            }
            None => {
                out.push('{');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn print_scan(printer: &Printer, report: &ScanReport) {
    printer.say(&printer.bold(&format!(
        "\ndustless scan — {} — {}ms — còn trống {}\n",
        report.platform,
        report.scanned_ms,
        bytes_of(report.free_before)
    )));
    if report.ignored_count > 0 {
        printer.say(&printer.dim(&format!("{} mục bị bỏ qua theo danh sách của bạn (dustless ignore list)", report.ignored_count)));
    }
    if report.findings.is_empty() {
        printer.say(&printer.dim("Không có gì để dọn."));
        return;
    }
    for finding in &report.findings {
        printer.say(&format!(
            "{} {}  {}d  {}",
            printer.badge(finding.tier),
            pad_start(&bytes_of(finding.bytes), 9),
            js_fixed(finding.age_days, 0),
            finding.rule_id
        ));
        printer.say(&format!("    {}", printer.dim(&finding.path)));
        for note in &finding.note {
            printer.say(&format!("    {}", printer.paint(hue(finding.tier), &describe_reason(note))));
        }
    }
    let green = report.totals.green;
    let yellow = report.totals.yellow;
    printer.say(&format!(
        "\n{} {} mục {} · {} {} mục {} · {} danh sách đỏ đã chặn\n{}\n",
        icon(Tier::Green),
        green.count,
        bytes_of(green.bytes),
        icon(Tier::Yellow),
        yellow.count,
        bytes_of(yellow.bytes),
        icon(Tier::Red),
        printer.bold(&format!("Thu hồi được {}", bytes_of(report.reclaimable)))
    ));
}

pub fn print_apply(printer: &Printer, result: &ApplyReport) {
    for outcome in &result.outcomes {
        let mark = match outcome.status {
            ApplyStatus::Deleted => printer.paint("32", "✔"),
            ApplyStatus::Failed => printer.paint("31", "✖"),
            ApplyStatus::Skipped => printer.paint("33", "–"),
        };
        printer.say(&format!("{mark} {}  {}  {}", pad_start(&bytes_of(outcome.bytes), 9), printer.dim(&outcome.rule_id), outcome.path));
        if let Some(detail) = &outcome.detail {
            printer.say(&format!("  {}", printer.dim(&describe_reason(detail))));
        }
    }
    printer.say(&format!("\n{}", printer.bold(&format!("Đã xóa {}", bytes_of(result.deleted_bytes)))));
    printer.say(&printer.dim(&format!("Dung lượng trống của volume tăng {}", bytes_of(result.freed))));
}
