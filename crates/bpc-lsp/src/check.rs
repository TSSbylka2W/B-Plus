use crate::json;
use bpc_diagnostics::{Diagnostic, Severity};
use std::fmt::Write as _;

pub fn check_source(path: &str, source: &str) -> Vec<Diagnostic> {
    let parsed = match bpc_parser::load_program(source, path) {
        Ok(program) => program,
        Err(diagnostics) => return diagnostics,
    };
    let resolution = match bpc_resolver::resolve_program(&parsed, path) {
        Ok(resolution) => resolution,
        Err(error) => return error.into_diagnostics(),
    };
    let checked = match bpc_typecheck::check_program(&parsed, &resolution, path) {
        Ok(checked) => checked,
        Err(error) => {
            let mut diagnostics = error.into_diagnostics();
            diagnostics.extend(bpc_strict::check_hard_style_syntax_with_source(
                &parsed, path, source,
            ));
            return diagnostics;
        }
    };
    let mut out = Vec::new();
    if let Err(error) = bpc_strict::check_strict(&parsed, &resolution, &checked, path) {
        out.extend(error.into_diagnostics());
        return out;
    }
    out.extend(bpc_strict::check_hard_style_with_source(
        &parsed,
        &resolution,
        &checked,
        path,
        source,
    ));
    out
}

pub fn offset_to_position(source: &str, offset: u32) -> (u32, u32) {
    let limit = usize::try_from(offset)
        .unwrap_or(usize::MAX)
        .min(source.len());
    let mut line = 0_u32;
    let mut column = 0_u32;
    for (index, ch) in source.char_indices() {
        if index >= limit {
            break;
        }
        if ch == '\n' {
            line += 1;
            column = 0;
        } else {
            column = column.saturating_add(u32::try_from(ch.len_utf16()).unwrap_or(1));
        }
    }
    (line, column)
}

pub fn position_to_offset(source: &str, line: u32, character: u32) -> Option<usize> {
    let mut current_line = 0_u32;
    let mut current_column = 0_u32;
    for (index, ch) in source.char_indices() {
        if current_line == line && current_column >= character {
            return Some(index);
        }
        if ch == '\n' {
            if current_line == line {
                return Some(index);
            }
            current_line += 1;
            current_column = 0;
        } else if current_line == line {
            current_column =
                current_column.saturating_add(u32::try_from(ch.len_utf16()).unwrap_or(1));
        }
    }
    (current_line == line).then_some(source.len())
}

fn severity_code(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 1,
        Severity::Warning => 2,
        Severity::Note => 3,
        Severity::Help => 4,
    }
}

pub fn diagnostics_json(source: &str, diagnostics: &[Diagnostic]) -> String {
    let mut parts = Vec::with_capacity(diagnostics.len());
    for diagnostic in diagnostics {
        let (start, end) = diagnostic
            .span()
            .map_or((0, 0), |span| (span.start(), span.end()));
        let (start_line, start_char) = offset_to_position(source, start);
        let (end_line, end_char) = offset_to_position(source, end.max(start));
        let mut item = String::new();
        let _ = write!(
            item,
            "{{\"range\":{{\"start\":{{\"line\":{start_line},\"character\":{start_char}}},\"end\":{{\"line\":{end_line},\"character\":{end_char}}}}},\"severity\":{},\"code\":\"{}\",\"source\":\"bpc\",\"message\":\"{}\"}}",
            severity_code(diagnostic.severity()),
            json::escape(diagnostic.id()),
            json::escape(diagnostic.message())
        );
        parts.push(item);
    }
    format!("[{}]", parts.join(","))
}
