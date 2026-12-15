use crate::diagnostic::{Diagnostic, RelatedInfo};
use crate::fix::Fix;
use crate::json_escape::write_escaped;
use std::fmt::{self, Write as _};

pub fn to_json_line(diagnostic: &Diagnostic) -> Result<String, fmt::Error> {
    let mut output = String::new();
    write_diagnostic(&mut output, diagnostic)?;
    Ok(output)
}

pub(crate) fn write_diagnostic(
    output: &mut String,
    diagnostic: &Diagnostic,
) -> Result<(), fmt::Error> {
    output.push('{');
    write_string_field(output, "id", diagnostic.id())?;
    output.push(',');
    write_string_field(output, "severity", diagnostic.severity().as_str())?;
    output.push(',');
    write_string_field(output, "stage", diagnostic.stage().as_str())?;
    output.push(',');
    write_string_field(output, "message", diagnostic.message())?;
    output.push(',');
    write_optional_field(output, "file", diagnostic.file())?;
    output.push(',');
    write_span(output, diagnostic)?;
    output.push(',');
    write_optional_field(output, "expected", diagnostic.expected())?;
    output.push(',');
    write_optional_field(output, "found", diagnostic.found())?;
    output.push(',');
    write_optional_field(output, "help", diagnostic.help())?;
    output.push(',');
    write_fixes(output, diagnostic.fixes())?;
    output.push(',');
    write_related(output, diagnostic.related())?;
    output.push(',');
    write_docs(output, diagnostic.docs())?;
    output.push(',');
    write_optional_field(output, "trace_id", diagnostic.trace_id())?;
    output.push('}');
    Ok(())
}

fn write_string_field(output: &mut String, key: &str, value: &str) -> fmt::Result {
    output.push('"');
    output.push_str(key);
    output.push_str("\":\"");
    write_escaped(output, value)?;
    output.push('"');
    Ok(())
}

fn write_optional_field(output: &mut String, key: &str, value: Option<&str>) -> fmt::Result {
    output.push('"');
    output.push_str(key);
    output.push_str("\":");
    match value {
        Some(text) => {
            output.push('"');
            write_escaped(output, text)?;
            output.push('"');
        }
        None => output.push_str("null"),
    }
    Ok(())
}

fn write_span(output: &mut String, diagnostic: &Diagnostic) -> fmt::Result {
    output.push_str("\"span\":");
    let Some(span) = diagnostic.span() else {
        output.push_str("null");
        return Ok(());
    };
    write!(
        output,
        "{{\"start\":{},\"end\":{}}}",
        span.start(),
        span.end()
    )
}

fn write_fixes(output: &mut String, fixes: &[Fix]) -> fmt::Result {
    output.push_str("\"fixes\":[");
    for (index, fix) in fixes.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        write_fix(output, fix)?;
    }
    output.push(']');
    Ok(())
}

fn write_fix(output: &mut String, fix: &Fix) -> fmt::Result {
    output.push('{');
    write_string_field(output, "title", fix.title())?;
    output.push(',');
    write_string_field(output, "safety", fix.safety().as_str())?;
    output.push_str(",\"edits\":[");
    for (index, edit) in fix.edits().iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        write!(
            output,
            "{{\"start\":{},\"end\":{},\"replacement\":\"",
            edit.start(),
            edit.end()
        )?;
        write_escaped(output, edit.replacement())?;
        output.push_str("\"}");
    }
    output.push_str("]}");
    Ok(())
}

fn write_related(output: &mut String, related: &[RelatedInfo]) -> fmt::Result {
    output.push_str("\"related\":[");
    for (index, info) in related.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        output.push('{');
        write_string_field(output, "file", info.file())?;
        write!(
            output,
            ",\"span\":{{\"start\":{},\"end\":{}}},",
            info.span().start(),
            info.span().end()
        )?;
        write_string_field(output, "message", info.message())?;
        output.push('}');
    }
    output.push(']');
    Ok(())
}

fn write_docs(output: &mut String, docs: &[String]) -> fmt::Result {
    output.push_str("\"docs\":[");
    for (index, doc) in docs.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        output.push('"');
        write_escaped(output, doc)?;
        output.push('"');
    }
    output.push(']');
    Ok(())
}
