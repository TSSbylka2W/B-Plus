use crate::verify_pool_types::{VerifyDiagnostic, diagnostic_item};

fn field_u32(line: &str, key: &str) -> Option<u32> {
    let pos = line.find(key)?;
    let rest = &line[pos + key.len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<u32>().ok()
}

fn json_string(line: &str, key: &str) -> Option<String> {
    let marker = format!("\"{key}\":\"");
    let pos = line.find(&marker)?;
    let rest = &line[pos + marker.len()..];
    let mut out = String::new();
    let mut escaped = false;
    for ch in rest.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    Some(out)
}

fn error_code(line: &str) -> String {
    let marker = "\"code\":{\"code\":\"";
    let Some(pos) = line.find(marker) else {
        return "E-RUST".to_owned();
    };
    let rest = &line[pos + marker.len()..];
    rest.find('"')
        .and_then(|end| rest.get(..end))
        .filter(|code| !code.is_empty())
        .unwrap_or("E-RUST")
        .to_owned()
}

pub fn unexpected_types(line: &str) -> Option<String> {
    let marker = "\"label\":\"expected `";
    let pos = line.find(marker)?;
    let rest = line.get(pos.saturating_add(marker.len())..)?;
    let end = rest.find('"')?;
    let label = rest.get(..end)?;
    if label.contains("found ") {
        Some(format!("expected `{label}"))
    } else {
        None
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceDiagnostic {
    pub file: String,
    pub line: u32,
    pub code: String,
    pub message: String,
}

pub fn parse_workspace_json(text: &str) -> Vec<WorkspaceDiagnostic> {
    let mut out = Vec::new();
    for line in text.lines() {
        if !line.contains("\"level\":\"error\"") || !line.contains("\"file_name\":\"") {
            continue;
        }
        let file = json_string(line, "file_name").unwrap_or_default();
        let line_start = field_u32(line, "\"line_start\":").unwrap_or(0);
        let message = json_string(line, "message").unwrap_or_else(|| "rustc error".to_owned());
        let code = error_code(line);
        out.push(WorkspaceDiagnostic {
            file,
            line: line_start,
            code,
            message: message.chars().take(240).collect(),
        });
        if out.len() >= 32 {
            break;
        }
    }
    out
}

pub fn parse_rustc_json(text: &str) -> Vec<VerifyDiagnostic> {
    let mut out = Vec::new();
    for line in text.lines() {
        if !line.contains("\"level\":\"error\"") {
            continue;
        }
        let Some(start) = field_u32(line, "\"byte_start\":") else {
            continue;
        };
        let end = field_u32(line, "\"byte_end\":").unwrap_or(start);
        let message = json_string(line, "message").unwrap_or_else(|| "rustc error".to_owned());
        let code = error_code(line);
        let message = if message == "mismatched types" {
            unexpected_types(line).map_or(message, |label| format!("mismatched types: {label}"))
        } else {
            message
        };
        out.push(diagnostic_item(
            &code,
            &message.chars().take(240).collect::<String>(),
            start,
            end,
            false,
        ));
        if out.len() >= 32 {
            break;
        }
    }
    out
}
