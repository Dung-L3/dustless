use super::schema::definitions;
use super::tools::{Args, ToolResult, Tools};
use super::RealCore;
use crate::cli::version;
use crate::ojson::{J, obj, render, text};
use crate::render::write_out;
use crate::util::Ctx;
use serde_json::Value;
use std::io::BufRead;

pub const PROTOCOL_VERSION: &str = "2025-06-18";
const SUPPORTED_PROTOCOLS: [&str; 3] = [PROTOCOL_VERSION, "2025-03-26", "2024-11-05"];
const INSTRUCTIONS: [&str; 4] = [
    "Dustless reclaims developer toolchain caches (Gradle, npm, pnpm, bun, uv, pub, Homebrew) on macOS, Windows and Linux.",
    "Workflow: doctor to verify the server, then scan (read-only) to see what is reclaimable, then apply with rule_ids.",
    "apply refuses to delete anything unless confirm is true. Show the user the plan, get explicit approval for the exact byte count, then re-send with confirm: true. Never set confirm yourself to unblock a call.",
    "Never pass a path as a rule id: apply only accepts rule ids from list_rules or scan.",
];

fn id_value(id: &Value) -> J {
    match id {
        Value::String(_) | Value::Number(_) => J::Val(id.clone()),
        _ => J::Null,
    }
}

fn reply(id: J, result: J) -> J {
    obj(vec![("jsonrpc", text("2.0")), ("id", id), ("result", result)])
}

pub fn failure(id: J, code: i64, message: &str) -> J {
    obj(vec![
        ("jsonrpc", text("2.0")),
        ("id", id),
        ("error", obj(vec![("code", J::Int(code)), ("message", text(message))])),
    ])
}

fn negotiate(requested: Option<&Value>) -> &'static str {
    match requested.and_then(Value::as_str) {
        Some(version) => SUPPORTED_PROTOCOLS.iter().find(|supported| **supported == version).copied().unwrap_or(PROTOCOL_VERSION),
        None => PROTOCOL_VERSION,
    }
}

fn tool_result(result: ToolResult) -> J {
    let mut pairs = vec![("content", J::Arr(vec![obj(vec![("type", text("text")), ("text", J::Str(result.text))])]))];
    if let Some(structured) = result.structured {
        pairs.push(("structuredContent", structured));
    }
    pairs.push(("isError", J::Bool(result.is_error)));
    obj(pairs)
}

fn error_result(message: String) -> J {
    obj(vec![
        ("content", J::Arr(vec![obj(vec![("type", text("text")), ("text", J::Str(message))])])),
        ("isError", J::Bool(true)),
    ])
}

fn display_name(name: Option<&Value>) -> String {
    match name {
        None => "undefined".to_string(),
        Some(Value::String(value)) => value.clone(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::Number(value)) => value.to_string(),
        Some(Value::Bool(value)) => value.to_string(),
        Some(_) => "[object Object]".to_string(),
    }
}

fn call_tool(id: J, name: Option<&Value>, arguments: Option<&Value>, tools: &Tools) -> J {
    let label = display_name(name);
    let known = name.and_then(Value::as_str).filter(|candidate| definitions().iter().any(|def| def.name == *candidate));
    let Some(tool) = known else {
        return failure(id, -32602, &format!("Unknown tool \"{label}\". Call tools/list for the available tools."));
    };
    let empty = Args::new();
    let params = match arguments {
        None | Some(Value::Null) => Ok(&empty),
        Some(Value::Object(map)) => Ok(map),
        Some(_) => Err("params must be an object".to_string()),
    };
    let outcome = params.and_then(|args| tools.run(tool, args).unwrap_or_else(|| Err(format!("unknown tool {tool}"))));
    reply(
        id,
        match outcome {
            Ok(result) => tool_result(result),
            Err(message) => error_result(format!("{tool} failed: {message}")),
        },
    )
}

pub fn handle_rpc(request: &Value, tools: &Tools) -> Option<J> {
    let Value::Object(raw) = request else {
        return Some(failure(J::Null, -32600, "Invalid Request: the payload must be a single JSON-RPC object, not a batch."));
    };
    let id = raw.get("id").map(id_value).unwrap_or(J::Null);
    let method = raw.get("method").and_then(Value::as_str).filter(|method| !method.is_empty());
    let versioned = raw.get("jsonrpc").and_then(Value::as_str) == Some("2.0");
    let Some(method) = method.filter(|_| versioned) else {
        return Some(failure(id, -32600, "Invalid Request: expected {\"jsonrpc\":\"2.0\",\"method\":string,\"id\":number|string}."));
    };
    if !raw.contains_key("id") {
        return None;
    }
    let params = raw.get("params").filter(|value| !value.is_null());
    match method {
        "initialize" => Some(reply(
            id,
            obj(vec![
                ("protocolVersion", text(negotiate(params.and_then(|p| p.get("protocolVersion"))))),
                ("capabilities", obj(vec![("tools", obj(vec![("listChanged", J::Bool(false))]))])),
                ("serverInfo", obj(vec![("name", text("dustless")), ("version", J::Str(version()))])),
                ("instructions", J::Str(INSTRUCTIONS.join("\n"))),
            ]),
        )),
        "notifications/initialized" | "notifications/cancelled" => None,
        "tools/list" => {
            let listed = definitions()
                .into_iter()
                .map(|def| obj(vec![("name", text(def.name)), ("description", text(def.description)), ("inputSchema", def.schema)]))
                .collect();
            Some(reply(id, obj(vec![("tools", J::Arr(listed))])))
        }
        "tools/call" => Some(call_tool(id, params.and_then(|p| p.get("name")), params.and_then(|p| p.get("arguments")), tools)),
        "ping" => Some(reply(id, obj(vec![]))),
        other => Some(failure(
            id,
            -32601,
            &format!("Unknown method \"{other}\". This server implements initialize, tools/list, tools/call and ping."),
        )),
    }
}

fn send(message: Option<J>) {
    if let Some(body) = message {
        write_out(&format!("{}\n", render(&body)));
    }
}

pub fn serve_mcp(ctx: &Ctx) -> i32 {
    let core = RealCore { ctx };
    let tools = Tools { core: &core, ctx };
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(&line) {
            Ok(parsed) => send(handle_rpc(&parsed, &tools)),
            Err(err) => send(Some(failure(J::Null, -32700, &format!("Parse error: {err}. Send one JSON-RPC object per line.")))),
        }
    }
    0
}
