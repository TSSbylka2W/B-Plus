use crate::mcp_json::{Json, parse};
use std::io::{BufRead, Write};

const PROTOCOL_VERSION: &str = "2024-11-05";

pub fn serve() -> Result<(), String> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|error| format!("cannot read MCP input: {error}"))?;
        let line = line.strip_prefix('\u{feff}').unwrap_or(&line);
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = handle_line(line) {
            writeln!(output, "{response}")
                .map_err(|error| format!("cannot write MCP output: {error}"))?;
            output
                .flush()
                .map_err(|error| format!("cannot flush MCP output: {error}"))?;
        }
    }
    Ok(())
}

fn handle_line(line: &str) -> Option<String> {
    let request = match parse(line) {
        Ok(value) => value,
        Err(message) => return Some(error_response(Json::Null, -32700, &message)),
    };
    let id = request.get("id").cloned().unwrap_or(Json::Null);
    let Some(method) = request.get("method").and_then(Json::as_str) else {
        return Some(error_response(id, -32600, "missing method"));
    };
    if method.starts_with("notifications/") {
        return None;
    }
    match method {
        "initialize" => Some(result_response(id, initialize(&request))),
        "ping" => Some(result_response(id, Json::object(Vec::new()))),
        "tools/list" => Some(result_response(id, tools_list())),
        "tools/call" => Some(call_tool(id, &request)),
        other => Some(error_response(
            id,
            -32601,
            &format!("unknown method `{other}`"),
        )),
    }
}

fn initialize(request: &Json) -> Json {
    let _ = crate::neuro_wake::wake_for_mcp();
    let version = request
        .get("params")
        .and_then(|params| params.get("protocolVersion"))
        .and_then(Json::as_str)
        .unwrap_or(PROTOCOL_VERSION);
    Json::object(vec![
        ("protocolVersion", Json::Str(version.to_owned())),
        (
            "capabilities",
            Json::object(vec![("tools", Json::object(Vec::new()))]),
        ),
        (
            "serverInfo",
            Json::object(vec![
                ("name", Json::Str("bpc".to_owned())),
                (
                    "version",
                    Json::Str(env!("CARGO_PKG_VERSION").replace('-', ".")),
                ),
            ]),
        ),
    ])
}

fn tools_list() -> Json {
    let tool = |name: &str, description: &str, property: &str, required: bool| {
        let properties = Json::object(vec![(
            property,
            Json::object(vec![("type", Json::Str("string".to_owned()))]),
        )]);
        let schema = if required {
            Json::object(vec![
                ("type", Json::Str("object".to_owned())),
                ("properties", properties),
                (
                    "required",
                    Json::Array(vec![Json::Str(property.to_owned())]),
                ),
            ])
        } else {
            Json::object(vec![
                ("type", Json::Str("object".to_owned())),
                ("properties", properties),
            ])
        };
        Json::object(vec![
            ("name", Json::Str(name.to_owned())),
            ("description", Json::Str(description.to_owned())),
            ("inputSchema", schema),
        ])
    };
    let mut tools = vec![
        tool(
            "bpc_check",
            "Type-check and strict-check a B-Plus source file",
            "path",
            true,
        ),
        tool(
            "bpc_explain",
            "Explain a B-Plus diagnostic code such as E0333",
            "code",
            true,
        ),
        tool(
            "bpc_guide",
            "Return B-Plus language guidance, optionally filtered by topic",
            "topic",
            false,
        ),
        crate::mcp_neuro::tool_definition(),
    ];
    tools.extend(crate::mcp_debug::tool_definitions());
    Json::object(vec![("tools", Json::Array(tools))])
}

fn call_tool(id: Json, request: &Json) -> String {
    let params = request.get("params");
    let name = params
        .and_then(|value| value.get("name"))
        .and_then(Json::as_str)
        .unwrap_or_default();
    let arguments = params.and_then(|value| value.get("arguments"));
    let outcome = match name {
        "bpc_check" => check_tool(arguments),
        "bpc_explain" => explain_tool(arguments),
        "bpc_guide" => Ok(guide_tool(arguments)),
        "neuro_agent" => crate::mcp_neuro::invoke(arguments),
        other => crate::mcp_debug::invoke(other, arguments)
            .unwrap_or_else(|| Err(format!("unknown tool `{other}`"))),
    };
    let (text, is_error) = match outcome {
        Ok(text) => (text, false),
        Err(text) => (text, true),
    };
    let content = Json::object(vec![(
        "content",
        Json::Array(vec![Json::object(vec![
            ("type", Json::Str("text".to_owned())),
            ("text", Json::Str(text)),
        ])]),
    )]);
    let mut entries = match content {
        Json::Object(entries) => entries,
        _ => Vec::new(),
    };
    entries.push(("isError".to_owned(), Json::Bool(is_error)));
    result_response(id, Json::Object(entries))
}

fn argument(arguments: Option<&Json>, key: &str) -> Option<String> {
    arguments
        .and_then(|value| value.get(key))
        .and_then(Json::as_str)
        .map(str::to_owned)
}

fn check_tool(arguments: Option<&Json>) -> Result<String, String> {
    let path = argument(arguments, "path").ok_or_else(|| "missing `path` argument".to_owned())?;
    let source =
        std::fs::read_to_string(&path).map_err(|error| format!("cannot read `{path}`: {error}"))?;
    match crate::pipeline::frontend_with_analysis(&source, &path) {
        Ok(_) => Ok("ok".to_owned()),
        Err(diagnostics) => {
            let mut text = String::new();
            for diagnostic in diagnostics {
                use std::fmt::Write as _;
                let _ = writeln!(text, "{}: {}", diagnostic.id(), diagnostic.message());
            }
            Err(text.trim_end().to_owned())
        }
    }
}

fn explain_tool(arguments: Option<&Json>) -> Result<String, String> {
    let code = argument(arguments, "code").ok_or_else(|| "missing `code` argument".to_owned())?;
    let entry = crate::explain::lookup(&code)?;
    Ok(crate::explain::render(entry, crate::explain::Format::Human))
}

fn guide_tool(arguments: Option<&Json>) -> String {
    let guide = crate::llms::render();
    let Some(topic) = argument(arguments, "topic") else {
        return guide.to_owned();
    };
    let needle = topic.trim().to_lowercase();
    if needle.is_empty() {
        return guide.to_owned();
    }
    let mut selected = String::new();
    let mut matching = false;
    for section in guide.split("\n## ").skip(1) {
        let heading = section.lines().next().unwrap_or_default();
        if heading.to_lowercase().contains(&needle) || section.to_lowercase().contains(&needle) {
            selected.push_str("## ");
            selected.push_str(section.trim_end());
            selected.push_str("\n\n");
            matching = true;
        }
    }
    if matching {
        selected.trim_end().to_owned()
    } else {
        guide.to_owned()
    }
}

fn result_response(id: Json, result: Json) -> String {
    Json::object(vec![
        ("jsonrpc", Json::Str("2.0".to_owned())),
        ("id", id),
        ("result", result),
    ])
    .render()
}

fn error_response(id: Json, code: i64, message: &str) -> String {
    Json::object(vec![
        ("jsonrpc", Json::Str("2.0".to_owned())),
        ("id", id),
        (
            "error",
            Json::object(vec![
                ("code", Json::Int(code)),
                ("message", Json::Str(message.to_owned())),
            ]),
        ),
    ])
    .render()
}
