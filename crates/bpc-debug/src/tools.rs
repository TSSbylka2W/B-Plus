use crate::{RunOutcome, compile_debug, render_layers, run_session};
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

#[must_use]
pub fn diagnostics_text(diagnostics: &[Diagnostic]) -> String {
    let mut text = String::new();
    for diagnostic in diagnostics {
        let _ = writeln!(text, "{}: {}", diagnostic.id(), diagnostic.message());
    }
    text.trim_end().to_owned()
}

pub fn layers_text(source: &str, file: &str) -> Result<String, String> {
    render_layers(source, file).map_err(|diagnostics| diagnostics_text(&diagnostics))
}

#[must_use]
pub fn build_script(breakpoints: &str, script: Option<&str>) -> String {
    let mut out = String::new();
    for part in breakpoints.split([',', ' ', ';']) {
        let part = part.trim();
        if part.parse::<u32>().is_ok() {
            let _ = writeln!(out, "b {part}");
        }
    }
    match script {
        Some(body) if !body.trim().is_empty() => {
            out.push_str(body);
            if !out.ends_with('\n') {
                out.push('\n');
            }
        }
        _ => out.push_str("c\n"),
    }
    out
}

pub fn debug_text(
    source: &str,
    file: &str,
    breakpoints: &str,
    script: Option<&str>,
) -> Result<String, String> {
    let program =
        compile_debug(source, file).map_err(|diagnostics| diagnostics_text(&diagnostics))?;
    let body = build_script(breakpoints, script);
    let capture = Capture::default();
    let outcome = run_session(
        program,
        Box::new(Cursor::new(body.into_bytes())),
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
