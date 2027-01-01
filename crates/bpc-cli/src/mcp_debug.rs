use crate::mcp_json::Json;
use bpc_debug::{RunOutcome, compile_debug, render_layers, run_session};
use bpc_diagnostics::Diagnostic;
use std::cell::RefCell;
use std::fmt::Write as _;
use std::io::{Cursor, Write};
use std::rc::Rc;

#[derive(Clone, Default)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Capture {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.borrow()).into_owned()
    }
}

fn argument(arguments: Option<&Json>, key: &str) -> Option<String> {
    arguments
        .and_then(|value| value.get(key))
        .and_then(Json::as_str)
        .map(str::to_owned)
}

fn string_property(description: &str) -> Json {
    Json::object(vec![
        ("type", Json::Str("string".to_owned())),
        ("description", Json::Str(description.to_owned())),
    ])
}

pub fn tool_definitions() -> Vec<Json> {
    let debug = Json::object(vec![
        ("name", Json::Str("bpc_debug".to_owned())),
        (
            "description",
            Json::Str(
                "Run a B-Plus program under the stepping debugger (bpc debug) non-interactively. Optional `script` is a newline-separated list of debugger commands (break <line>, continue, next, step, finish, locals, regs, print <name>, disas, backtrace, quit); optional `breakpoints` is a comma-separated line list. Returns the debugger transcript, program output and runtime error location (file:line:column in function).".to_owned(),
            ),
        ),
        (
            "inputSchema",
            Json::object(vec![
                ("type", Json::Str("object".to_owned())),
                (
                    "properties",
                    Json::object(vec![
                        ("path", string_property("path to the .bplus source file")),
                        (
                            "script",
                            string_property("debugger commands, default `c` (continue)"),
                        ),
                        (
                            "breakpoints",
                            string_property("comma-separated source lines for breakpoints"),
                        ),
                    ]),
                ),
                (
                    "required",
                    Json::Array(vec![Json::Str("path".to_owned())]),
                ),
            ]),
        ),
    ]);
    let layers = Json::object(vec![
        ("name", Json::Str("bpc_layers".to_owned())),
        (
            "description",
            Json::Str(
                "Compile a B-Plus file through the strict pipeline and return every intermediate layer as text: HIR, BIR, MIR (with source line markers), CFG and LLVM IR.".to_owned(),
            ),
        ),
        (
            "inputSchema",
            Json::object(vec![
                ("type", Json::Str("object".to_owned())),
                (
                    "properties",
                    Json::object(vec![(
                        "path",
                        string_property("path to the .bplus source file"),
                    )]),
                ),
                (
                    "required",
                    Json::Array(vec![Json::Str("path".to_owned())]),
                ),
            ]),
        ),
    ]);
    vec![debug, layers]
}

pub fn invoke(name: &str, arguments: Option<&Json>) -> Option<Result<String, String>> {
    match name {
        "bpc_debug" => Some(debug_tool(arguments)),
        "bpc_layers" => Some(layers_tool(arguments)),
        _ => None,
    }
}

fn render_diagnostics(diagnostics: &[Diagnostic]) -> String {
    let mut text = String::new();
    for diagnostic in diagnostics {
        let _ = writeln!(text, "{}: {}", diagnostic.id(), diagnostic.message());
    }
    text.trim_end().to_owned()
}

fn source_of(arguments: Option<&Json>) -> Result<(String, String), String> {
    let path = argument(arguments, "path").ok_or_else(|| "missing `path` argument".to_owned())?;
    let source =
        std::fs::read_to_string(&path).map_err(|error| format!("cannot read `{path}`: {error}"))?;
    Ok((path, source))
}

fn layers_tool(arguments: Option<&Json>) -> Result<String, String> {
    let (path, source) = source_of(arguments)?;
    render_layers(&source, &path).map_err(|diagnostics| render_diagnostics(&diagnostics))
}

fn debug_script(arguments: Option<&Json>) -> String {
    let mut script = String::new();
    if let Some(breakpoints) = argument(arguments, "breakpoints") {
        for part in breakpoints.split([',', ' ', ';']) {
            if part.trim().parse::<u32>().is_ok() {
                let _ = writeln!(script, "b {}", part.trim());
            }
        }
    }
    match argument(arguments, "script") {
        Some(body) if !body.trim().is_empty() => {
            script.push_str(&body);
            if !script.ends_with('\n') {
                script.push('\n');
            }
        }
        _ => script.push_str("c\n"),
    }
    script
}

fn debug_tool(arguments: Option<&Json>) -> Result<String, String> {
    let (path, source) = source_of(arguments)?;
    let program = compile_debug(&source, &path).map_err(|diagnostics| render_diagnostics(&diagnostics))?;
    let script = debug_script(arguments);
    let capture = Capture::default();
    let outcome = run_session(
        program,
        Box::new(Cursor::new(script.into_bytes())),
        Box::new(capture.clone()),
    );
    let transcript = capture.text();
    match outcome {
        Ok(RunOutcome::Finished { stdout }) => Ok(format!(
            "{transcript}program finished\noutput: {}",
            String::from_utf8_lossy(&stdout).trim_end()
        )),
        Ok(RunOutcome::Aborted) => Ok(format!("{transcript}debug session aborted (quit command)")),
        Err(error) => Err(format!("{transcript}runtime error: {error}")),
    }
}
