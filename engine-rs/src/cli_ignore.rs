use crate::cli::{Args, emit};
use crate::ignore::{add_ignore, ignore_path, load_ignores, remove_ignore};
use crate::render::Printer;
use crate::rules::load_rules;
use crate::types::SCHEMA_VERSION;
use crate::util::Ctx;
use serde_json::json;

pub fn run_ignore(ctx: &Ctx, args: &Args, printer: &Printer, sub: &str, rest: &[&str]) -> Result<i32, String> {
    match sub {
        "list" => {
            if !rest.is_empty() {
                return Err("dùng: dustless ignore list".to_string());
            }
            let rules = load_rules(ctx, None)?;
            let entries = load_ignores(ctx)?;
            if args.flag("json") {
                let listed: Vec<_> = entries
                    .iter()
                    .map(|entry| {
                        let desc = rules.iter().find(|rule| rule.id == entry.rule_id).map(|rule| rule.desc.clone());
                        json!({ "ruleId": entry.rule_id, "path": entry.path, "desc": desc })
                    })
                    .collect();
                emit(&json!({ "schemaVersion": SCHEMA_VERSION, "entries": listed }));
                return Ok(0);
            }
            if entries.is_empty() {
                printer.say("Danh sách bỏ qua trống.");
                return Ok(0);
            }
            for entry in &entries {
                printer.say(&format!("{:<26} {}", entry.rule_id, entry.path));
            }
            printer.say(&format!("\n{} mục · nguồn: {}", entries.len(), ignore_path(ctx)));
            Ok(0)
        }
        "add" | "remove" => {
            let [rule_id, path] = rest else { return Err(format!("dùng: dustless ignore {sub} <rule-id> <path>")) };
            if rule_id.is_empty() || path.is_empty() {
                return Err(format!("dùng: dustless ignore {sub} <rule-id> <path>"));
            }
            let (entry, changed) = if sub == "add" { add_ignore(ctx, rule_id, path)? } else { remove_ignore(ctx, rule_id, path)? };
            if args.flag("json") {
                emit(&json!({ "schemaVersion": SCHEMA_VERSION, "changed": changed, "entry": entry }));
                return Ok(0);
            }
            let place = format!("{} ở {}", entry.rule_id, entry.path);
            printer.say(&match (sub, changed) {
                ("add", true) => format!("đã bỏ qua {place}"),
                ("add", false) => format!("đã có sẵn trong danh sách bỏ qua: {place}"),
                (_, true) => format!("đã gỡ khỏi danh sách bỏ qua: {place}"),
                (_, false) => format!("không có trong danh sách bỏ qua: {place}"),
            });
            Ok(0)
        }
        other => Err(format!("ignore: lệnh con không hợp lệ \"{other}\"")),
    }
}
