use crate::commands::HELP;
use crate::error::CliError;
use bpc_diagnostics::Diagnostic;
use std::io::Write;

pub fn report(error: &CliError) {
    match error {
        CliError::Usage(message) => emit(&format!("error: {message}\n\n{HELP}")),
        CliError::Io(message) | CliError::Runtime(message) => {
            emit(&format!("error: {message}\n"));
        }
        CliError::Diagnostics(items) => {
            let mut text = String::new();
            for item in items {
                text.push_str(&diagnostic(item));
                text.push('\n');
            }
            emit(&text);
        }
    }
}

fn diagnostic(item: &Diagnostic) -> String {
    let mut text = format!(
        "{}{}[{}]: {}",
        location(item),
        item.severity().as_str(),
        item.id(),
        item.message()
    );
    if let Some(help) = item.help() {
        text.push_str("\n  help: ");
        text.push_str(help);
    }
    for fix in item.fixes() {
        text.push_str("\n  fix [");
        text.push_str(fix.safety().as_str());
        text.push_str("]: ");
        text.push_str(fix.title());
    }
    text
}

fn location(item: &Diagnostic) -> String {
    let file = item.file().unwrap_or("<unknown>");
    item.span().map_or_else(
        || format!("{file}: "),
        |span| format!("{file}:{}:{}: ", span.start(), span.end()),
    )
}

fn emit(text: &str) {
    let stderr = std::io::stderr();
    let mut handle = stderr.lock();
    let _ = handle.write_all(text.as_bytes());
}
