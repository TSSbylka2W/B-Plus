use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn bpc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bpc"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bpc-tooling-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn llms_prints_embedded_guide() {
    let output = bpc().arg("llms").output().expect("run bpc llms");
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("# B-Plus Language Guide for LLMs"));
    assert!(text.contains("bpc mcp"));
}

#[test]
fn init_creates_and_runs_starter_project() {
    let dir = temp_dir("init");
    let project = dir.join("starter");
    let project_text = project.to_string_lossy().into_owned();
    let output = bpc()
        .args(["init", &project_text])
        .output()
        .expect("run bpc init");
    assert!(output.status.success());
    let source = project.join("main.bplus");
    assert!(source.exists());
    assert!(project.join("llms.txt").exists());
    let run = bpc().arg("run").arg(&source).output().expect("run starter");
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "hello from B-Plus"
    );
    let again = bpc()
        .args(["init", &project_text])
        .output()
        .expect("rerun bpc init");
    assert!(!again.status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mcp_serves_initialize_list_and_tools() {
    let dir = temp_dir("mcp");
    let source = dir.join("ok.bplus");
    std::fs::write(&source, "fn main() { print(\"ok\") }\n").expect("write source");
    let source_text = source.to_string_lossy().replace('\\', "/");
    let check_line = format!(
        r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"bpc_check","arguments":{{"path":"{source_text}"}}}}}}"#
    );
    let request = format!(
        "{}\n{}\n{}\n{}\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bpc_explain","arguments":{"code":"E0333"}}}"#,
        check_line
    );
    let mut child = bpc()
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn bpc mcp");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(request.as_bytes())
        .expect("write requests");
    let output = child.wait_with_output().expect("wait for mcp");
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4);
    assert!(lines[0].contains("\"protocolVersion\""));
    assert!(lines[1].contains("bpc_check"));
    assert!(lines[1].contains("bpc_explain"));
    assert!(lines[1].contains("bpc_guide"));
    assert!(lines[2].contains("E0333"));
    assert!(lines[3].contains("ok"));
    assert!(lines[3].contains("\"isError\":false"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mcp_reports_parse_and_method_errors() {
    let request = "{\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"missing\"}\n";
    let mut child = bpc()
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn bpc mcp");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(request.as_bytes())
        .expect("write requests");
    let output = child.wait_with_output().expect("wait for mcp");
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("-32700"));
    assert!(lines[1].contains("-32601"));
}

#[test]
fn graph_emits_mermaid_and_html_diagrams() {
    let dir = temp_dir("graph");
    let source = dir.join("plan.bplus");
    std::fs::write(
        &source,
        "state Wait {\n    timeout(5) -> Done\n}\nfinal state Done { }\n",
    )
    .expect("write source");
    let source_text = source.to_string_lossy().into_owned();
    let output = bpc()
        .args(["graph", &source_text])
        .output()
        .expect("run bpc graph");
    assert!(output.status.success());
    let mermaid = String::from_utf8_lossy(&output.stdout);
    assert!(mermaid.contains("stateDiagram-v2"), "{mermaid}");
    assert!(mermaid.contains("[*] --> Wait"), "{mermaid}");
    assert!(mermaid.contains("timeout"), "{mermaid}");
    let page = dir.join("plan.html");
    let page_text = page.to_string_lossy().into_owned();
    let html = bpc()
        .args(["graph", &source_text, "--html", "-o", &page_text])
        .output()
        .expect("run bpc graph --html");
    assert!(html.status.success());
    let text = std::fs::read_to_string(&page).expect("read html");
    assert!(text.starts_with("<!DOCTYPE html>"));
    assert!(text.contains("<svg class=\"diagram\""), "{text}");
    assert!(text.contains("PLAN state machine"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
