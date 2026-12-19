use crate::diag_log::{append, lines};
use crate::error::CliError;
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};

fn sample() -> CliError {
    let diagnostic = Diagnostic::try_new("E0101", Severity::Error, Stage::Frontend, "unknown name")
        .map(|item| {
            item.with_file("sample.bplus".to_owned())
                .with_span(ByteSpan::saturating_new(4, 9))
                .with_help("declare it")
        });
    match diagnostic {
        Ok(item) => CliError::Diagnostics(vec![item]),
        Err(error) => CliError::Runtime(error.to_string()),
    }
}

#[test]
fn diagnostic_lines_include_envelope_and_payload() {
    let arguments = vec!["check".to_owned(), "sample.bplus".to_owned()];
    let output = lines(&sample(), &arguments);
    assert_eq!(output.len(), 1);
    let line = &output[0];
    assert!(line.starts_with("{\"ts\":"));
    assert!(line.contains("\"event\":\"diagnostic\""));
    assert!(line.contains("\"kind\":\"diagnostics\""));
    assert!(line.contains("\"args\":[\"check\",\"sample.bplus\"]"));
    assert!(line.contains("\"diagnostic\":{"));
    assert!(line.contains("E0101"));
    assert!(line.ends_with('}'));
}

#[test]
fn message_lines_escape_quotes_and_newlines() {
    let arguments = vec!["bad\"arg".to_owned()];
    let output = lines(
        &CliError::Usage("line1\nline2\t\"q\"".to_owned()),
        &arguments,
    );
    assert_eq!(output.len(), 1);
    let line = &output[0];
    assert!(line.contains("\"kind\":\"usage\""));
    assert!(line.contains("bad\\\"arg"));
    assert!(line.contains("line1\\nline2\\t\\\"q\\\""));
}

#[test]
fn append_creates_and_extends_jsonl_file() {
    let path = std::env::temp_dir().join("bpc_diag_log_append_test.jsonl");
    let _ = std::fs::remove_file(&path);
    let text = path.to_string_lossy().into_owned();
    let first = lines(&CliError::Io("boom".to_owned()), &[]);
    append(&text, &first);
    append(&text, &first);
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(content.lines().count(), 2);
    assert!(
        content
            .lines()
            .all(|line| line.contains("\"message\":\"boom\""))
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn runtime_and_io_errors_become_message_lines() {
    let arguments = vec!["run".to_owned(), "x.bplus".to_owned()];
    let io = lines(&CliError::Io("cannot read".to_owned()), &arguments);
    let runtime = lines(&CliError::Runtime("trap".to_owned()), &arguments);
    assert!(io[0].contains("\"kind\":\"io\""));
    assert!(io[0].contains("\"message\":\"cannot read\""));
    assert!(runtime[0].contains("\"kind\":\"runtime\""));
    assert!(runtime[0].contains("\"message\":\"trap\""));
}
