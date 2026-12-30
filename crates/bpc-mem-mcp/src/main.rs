#![forbid(unsafe_code)]

mod check;
mod codeinject;
mod diagnostics;
mod facts;
mod json;
mod lifecycle;
mod memory;
mod neuro_agent;
mod repeat;
mod vault_io;

use json::{Value, escape, parse};
use std::io::{BufRead, Write};
use std::process::ExitCode;

const PROTOCOL_VERSION: &str = "2024-11-05";
const TOOLS_JSON: &str = r#"{"tools":[{"name":"mem7d_recall","description":"Recall from the built-in 7D vault. Default scope is Core L1-L5 (compiler crates, stdlib, rules; 1800-token budget); L6/L7 sandbox examples/tests appear only when the query explicitly asks example or pattern, or when layers includes bits 32/64. Use a concrete layer mask for code searches instead of 127: layers=8 (L4) for Rust file map and pipeline traces, layers=4 (L3) for contracts and E-codes. Exact snake_case/CamelCase symbols hit the symbol hash map directly.","inputSchema":{"type":"object","properties":{"query":{"type":"string","description":"Search query; default searches Core L1-L5 only"},"layers":{"type":"integer","description":"Bitmask of layers 1-7 (L1=1,L2=2,L3=4,L4=8,L5=16,L6=32,L7=64); default 31 Core only"},"budget":{"type":"integer","description":"Token budget, default 1800"}},"required":["query"]}},{"name":"mem7d_search","description":"Literal substring search across workspace .rs, .bplus and .md files returning file:line matches with numbered context lines. Use instead of grep/rg/Get-ChildItem","inputSchema":{"type":"object","properties":{"query":{"type":"string","description":"Literal text to find"},"path":{"type":"string","description":"Optional path prefix filter such as crates/bpc-vault"},"limit":{"type":"integer","description":"Max hits, default 20"},"ignore_case":{"type":"boolean","description":"Case-insensitive literal match"}},"required":["query"]}},{"name":"mem7d_refs","description":"Symbol reference graph from the vault call graph: definitions with line ranges and all call sites with file:line and caller name. Use instead of grep for where a function is defined/called","inputSchema":{"type":"object","properties":{"symbol":{"type":"string","description":"Function or method name"}},"required":["symbol"]}},{"name":"mem7d_files","description":"List workspace .rs/.bplus/.md files matching a path prefix and glob pattern with exact line counts. Use instead of glob/Get-ChildItem/dir","inputSchema":{"type":"object","properties":{"path":{"type":"string","description":"Optional path prefix such as crates/bpc-vault"},"pattern":{"type":"string","description":"Optional glob such as *.rs or lib.rs; matched against file name or full path when it contains /"},"limit":{"type":"integer","description":"Max files, default 80"}}}},{"name":"mem7d_store","description":"Store or update a short (<=600 chars) verified postmortem/fact in the B-Plus 7D vault; paths, symbols, and E0xxx codes are existence-gated; similar facts (>70% BitPlane Jaccard) overwrite instead of duplicating","inputSchema":{"type":"object","properties":{"fact":{"type":"string","description":"Verified fact, contract, E-code, or postmortem formatted as Симптом -> Причина -> Как проверять"},"domain":{"type":"string","description":"Layer domain: syntax, types, memory, contracts, errors, postmortem, deps, hardware, testing, patterns, or 1-7"}},"required":["fact","domain"]}},{"name":"mem7d_briefing","description":"ONE call before any work: global invariants + imports, CHANGED files, RECENT newest memory facts, signatures with line ranges, exact file line counts, targeted files, knowledge and matching postmortems (max 1500 chars). Replaces grep/glob/status/Read; afterwards use mem7d_file for exact numbered source or mem7d_context for a symbol/rule instead of opening files","inputSchema":{"type":"object","properties":{"task":{"type":"string","description":"Current coding task or file/function topic"}},"required":["task"]}},{"name":"mem7d_file","description":"Use this instead of Read/Get-Content for any workspace file: imports, exact signatures with line spans, example call, related tests with cargo commands, full numbered source (up to 300 lines) with continue hint, full focused function body with focus:\"name\", outline signatures with mode:\"outline\", or numbered lines:\"a..b\" (up to 40 lines per request). Never Read the file afterwards; edit from the numbered source returned here. Warns WARN line if file or function nears/breaks the <=300/<=100 line invariants or contains comments","inputSchema":{"type":"object","properties":{"path":{"type":"string","description":"Workspace-relative file path"},"focus":{"type":"string","description":"Optional function or type name to focus the snippet on"},"lines":{"type":"string","description":"Optional 1-based line range such as 12..28"},"mode":{"type":"string","description":"Optional mode: outline returns signatures with line spans only"}},"required":["path"]}},{"name":"mem7d_context","description":"One-call context package for a file, symbol, or vault knowledge/postmortem id: exact signatures, full numbered code bodies for long functions read from the workspace, struct/enum definitions, callees, callers, and matching L2/L3 subsystem, postmortem, or strict rules. Use instead of Read","inputSchema":{"type":"object","properties":{"target":{"type":"string","description":"Workspace-relative path or symbol name"}},"required":["target"]}},{"name":"sync_tree","description":"Refresh vault.idx auto-index: crates/**/*.rs and std/**/*.bplus exact line counts and signatures, CODE_RULES.md and AGENTS/*.md rules, bpc-strict E-codes, and postmortems. Prints WARN lines for files >=290/300 lines or with comments","inputSchema":{"type":"object","properties":{}}},{"name":"mem7d_check","description":"One-call build/test check: runs cargo clippy --all-targets -- -D warnings or cargo test with the correct Windows toolchain, captures output, automatically runs mem7d_ingest on failures (E0xxx, test panics, rustc/clippy --> path:line:col), and returns diagnosis plus code context","inputSchema":{"type":"object","properties":{"crate":{"type":"string","description":"Optional package name for -p, or workspace for --workspace; default workspace"},"test":{"type":"boolean","description":"Run cargo test instead of clippy, default false"}}}},{"name":"mem7d_ingest","description":"Compiler-in-the-loop feedback: ingest bpc check, cargo test, clippy or rustc diagnostics, extract E0xxx codes, test panics/assertion failures, or any --> path:line:col location, store a broken-to-fixed example, and immediately return mem7d_context for the first E0xxx code and first file:line diagnostic location","inputSchema":{"type":"object","properties":{"output":{"type":"string","description":"Raw compiler, clippy, rustc or test error output containing E0xxx codes, test failures, or --> path:line:col diagnostics"},"fix":{"type":"string","description":"Optional description of the applied fix"},"domain":{"type":"string","description":"Optional vault domain, defaults to errors"}},"required":["output"]}},{"name":"neuro_agent","description":"Delegate a minimal code blueprint to the local GPU SNN executor: 7D Vault context -> wgpu generation -> bpc strict/cargo check -> STDP reward update -> write target file and update Vault. Fields: language (rust|bplus), target_file, signature, task, root.","inputSchema":{"type":"object","properties":{"language":{"type":"string","description":"rust or bplus"},"target_file":{"type":"string","description":"target file path relative to root"},"signature":{"type":"string","description":"exact function or struct signature"},"task":{"type":"string","description":"concise contract or logic description"},"root":{"type":"string","description":"workspace root, defaults to cwd"}},"required":["language","target_file","signature","task"]}}]}"#;

fn main() -> ExitCode {
    match serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn serve() -> Result<(), String> {
    vault_io::startup_sync();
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
        Err(message) => return Some(error_response(&Value::Null, -32700, &message)),
    };
    let id = request.get("id");
    let Some(method) = request.get("method").and_then(Value::str) else {
        return Some(error_response(
            id.unwrap_or(&Value::Null),
            -32600,
            "missing method",
        ));
    };
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap_or(&Value::Null);
    match method {
        "initialize" => Some(result_response(id, &initialize(&request))),
        "ping" => Some(result_response(id, "{}")),
        "tools/list" => Some(result_response(id, TOOLS_JSON)),
        "tools/call" => Some(call_tool(id, &request)),
        other => Some(error_response(
            id,
            -32601,
            &format!("unknown method `{other}`"),
        )),
    }
}

fn initialize(request: &Value) -> String {
    let version = request
        .get("params")
        .and_then(|params| params.get("protocolVersion"))
        .and_then(Value::str)
        .unwrap_or(PROTOCOL_VERSION);
    format!(
        "{{\"protocolVersion\":\"{}\",\"capabilities\":{{\"tools\":{{}}}},\"serverInfo\":{{\"name\":\"bpc-mem7d\",\"version\":\"{}\"}},\"instructions\":\"В bpc-mem7d уже загружена 100% актуальная карта всех файлов, сигнатур, строк и E-кодов проекта. Вызов mem7d_briefing заменяет grep, glob, git status и чтение файлов — в 95% случаев после него можно сразу писать код. Сначала mem7d_briefing(task); для исходника, сигнатур, тела функции или outline вызывай mem7d_file(path), для символа/правила — mem7d_context(target), для литерального поиска по коду — mem7d_search(query) вместо Read или grep. Перед каждым шагом mem7d_recall, после изменений и postmortem mem7d_store. При изменении FFI или интринсиков пересобирай bpc-sys --release для libbpc_rt.a.\"}}",
        escape(version),
        env!("CARGO_PKG_VERSION").replace('-', ".")
    )
}

fn call_tool(id: &Value, request: &Value) -> String {
    let params = request.get("params");
    let name = params
        .and_then(|value| value.get("name"))
        .and_then(Value::str)
        .unwrap_or_default();
    let arguments = params.and_then(|value| value.get("arguments"));
    let outcome = match name {
        "mem7d_recall" => argument(arguments, "query").map_or_else(
            || Err("missing `query` argument".to_owned()),
            |query| {
                let layers = int_argument(arguments, "layers")
                    .and_then(|value| u8::try_from(value).ok().filter(|value| *value <= 127));
                let budget = int_argument(arguments, "budget")
                    .and_then(|value| usize::try_from(value).ok())
                    .filter(|value| *value > 0);
                memory::recall_tool(&query, layers, budget)
            },
        ),
        "mem7d_search" => argument(arguments, "query").map_or_else(
            || Err("missing `query` argument".to_owned()),
            |query| {
                let limit = int_argument(arguments, "limit")
                    .and_then(|value| usize::try_from(value).ok());
                memory::search_tool(
                    &query,
                    argument(arguments, "path").as_deref(),
                    limit,
                    bool_argument(arguments, "ignore_case"),
                )
            },
        ),
        "mem7d_refs" => argument(arguments, "symbol").map_or_else(
            || Err("missing `symbol` argument".to_owned()),
            |symbol| memory::refs_tool(&symbol),
        ),
        "mem7d_files" => {
            let limit = int_argument(arguments, "limit")
                .and_then(|value| usize::try_from(value).ok());
            Ok(memory::files_tool(
                argument(arguments, "path").as_deref(),
                argument(arguments, "pattern").as_deref(),
                limit,
            ))
        }
        "mem7d_store" => match (argument(arguments, "fact"), argument(arguments, "domain")) {
            (Some(fact), Some(domain)) => facts::store_tool(&fact, &domain),
            (None, _) => Err("missing `fact` argument".to_owned()),
            (_, None) => Err("missing `domain` argument".to_owned()),
        },
        "mem7d_briefing" => argument(arguments, "task").map_or_else(
            || Err("missing `task` argument".to_owned()),
            |task| memory::briefing_tool(&task),
        ),
        "mem7d_file" => argument(arguments, "path").map_or_else(
            || Err("missing `path` argument".to_owned()),
            |path| {
                memory::file_tool(
                    &path,
                    argument(arguments, "focus").as_deref(),
                    argument(arguments, "lines").as_deref(),
                    argument(arguments, "mode").as_deref(),
                )
            },
        ),
        "mem7d_context" => argument(arguments, "target").map_or_else(
            || Err("missing `target` argument".to_owned()),
            |target| memory::context_tool(&target),
        ),
        "sync_tree" => memory::sync_tool(),
        "mem7d_check" => check::check_tool(
            argument(arguments, "crate").as_deref(),
            bool_argument(arguments, "test"),
        ),
        "mem7d_ingest" => argument(arguments, "output").map_or_else(
            || Err("missing `output` argument".to_owned()),
            |output| {
                diagnostics::ingest_tool(
                    &output,
                    argument(arguments, "fix").as_deref(),
                    argument(arguments, "domain").as_deref(),
                )
            },
        ),
        "neuro_agent" => neuro_agent::invoke(arguments),
        other => Err(format!("unknown tool `{other}`")),
    };
    let (text, is_error) = match outcome {
        Ok(text) => (text, false),
        Err(text) => (text, true),
    };
    let result = format!(
        "{{\"content\":[{{\"type\":\"text\",\"text\":\"{}\"}}],\"isError\":{is_error}}}",
        escape(&text)
    );
    result_response(id, &result)
}

fn id_json(id: &Value) -> String {
    match id {
        Value::Str(text) => format!("\"{}\"", escape(text)),
        Value::Int(value) => value.to_string(),
        _ => "null".to_owned(),
    }
}

fn result_response(id: &Value, result: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{result}}}",
        id_json(id)
    )
}

fn error_response(id: &Value, code: i64, message: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{},\"error\":{{\"code\":{code},\"message\":\"{}\"}}}}",
        id_json(id),
        escape(message)
    )
}

fn argument(arguments: Option<&Value>, key: &str) -> Option<String> {
    arguments
        .and_then(|value| value.get(key))
        .and_then(Value::str)
        .map(str::to_owned)
}

fn int_argument(arguments: Option<&Value>, key: &str) -> Option<i64> {
    match arguments.and_then(|value| value.get(key)) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

fn bool_argument(arguments: Option<&Value>, key: &str) -> bool {
    matches!(
        arguments.and_then(|value| value.get(key)),
        Some(Value::Bool(true))
    )
}
