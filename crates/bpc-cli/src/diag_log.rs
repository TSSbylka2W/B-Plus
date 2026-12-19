use crate::error::CliError;
use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::Write as _;

pub fn record(error: &CliError, command: &[String]) {
    let Ok(path) = std::env::var("BPC_DIAG_LOG") else {
        return;
    };
    if path.trim().is_empty() {
        return;
    }
    let lines = lines(error, command);
    append(&path, &lines);
}

pub fn lines(error: &CliError, command: &[String]) -> Vec<String> {
    let ts = timestamp();
    match error {
        CliError::Diagnostics(items) => items
            .iter()
            .map(|item| {
                let payload =
                    bpc_diagnostics::to_json_line(item).unwrap_or_else(|_| String::from("{}"));
                diagnostic_line(command, &payload, &ts)
            })
            .collect(),
        CliError::Usage(message) => vec![message_line(command, "usage", message, &ts)],
        CliError::Io(message) => vec![message_line(command, "io", message, &ts)],
        CliError::Runtime(message) => vec![message_line(command, "runtime", message, &ts)],
    }
}

pub fn append(path: &str, lines: &[String]) {
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    for line in lines {
        if file.write_all(line.as_bytes()).is_err() || file.write_all(b"\n").is_err() {
            return;
        }
    }
    let _ = file.flush();
}

fn timestamp() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or_else(
            |_| String::from("0.000000000"),
            |elapsed| format!("{}.{:09}", elapsed.as_secs(), elapsed.subsec_nanos()),
        )
}

fn header(command: &[String], kind: &str, ts: &str) -> String {
    let mut line = String::from("{\"ts\":");
    line.push_str(ts);
    line.push_str(",\"event\":\"diagnostic\",\"kind\":\"");
    push_escaped(&mut line, kind);
    line.push_str("\",\"args\":[");
    for (index, arg) in command.iter().enumerate() {
        if index > 0 {
            line.push(',');
        }
        line.push('"');
        push_escaped(&mut line, arg);
        line.push('"');
    }
    line.push(']');
    line
}

fn diagnostic_line(command: &[String], payload: &str, ts: &str) -> String {
    let mut line = header(command, "diagnostics", ts);
    line.push_str(",\"diagnostic\":");
    line.push_str(payload);
    line.push('}');
    line
}

fn message_line(command: &[String], kind: &str, message: &str, ts: &str) -> String {
    let mut line = header(command, kind, ts);
    line.push_str(",\"message\":\"");
    push_escaped(&mut line, message);
    line.push_str("\"}");
    line
}

fn push_escaped(output: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            ch if ch < ' ' => {
                let _ = write!(output, "\\u{:04x}", u32::from(ch));
            }
            ch => output.push(ch),
        }
    }
}
