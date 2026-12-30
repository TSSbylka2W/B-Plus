use super::maybe_tool_call;
use super::super::neuro_serve_tools_http::handle_tool_turn;
use crate::neuro_json::parse;
use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::thread;

fn request(prompt: &str, with_tools: bool) -> crate::neuro_json::Json {
    let tools = if with_tools {
        ",\"tools\":[{\"type\":\"function\",\"function\":{\"name\":\"add\",\"parameters\":{\"type\":\"object\",\"properties\":{\"a\":{\"type\":\"integer\"},\"b\":{\"type\":\"integer\"}}}}},{\"type\":\"function\",\"function\":{\"name\":\"echo\",\"parameters\":{\"type\":\"object\",\"properties\":{\"text\":{\"type\":\"string\"}}}}}]"
    } else {
        ""
    };
    let text = format!(
        "{{\"model\":\"neuro-7d\",\"messages\":[{{\"role\":\"user\",\"content\":\"{}\"}}]{tools}}}",
        prompt.replace('"', "\\\"")
    );
    parse(&text).expect("json")
}

fn run_turn(parsed: &crate::neuro_json::Json, prompt: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("listen");
    let address = listener.local_addr().expect("addr");
    let parsed = parsed.clone();
    let prompt = prompt.to_owned();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        handle_tool_turn(&mut stream, &parsed, &prompt, "neuro-7d", false);
    });
    let mut client = TcpStream::connect(address).expect("connect");
    let mut buffer = String::new();
    client.read_to_string(&mut buffer).expect("read");
    handle.join().expect("join");
    buffer
}

#[test]
fn tool_call_is_emitted_when_tool_named() {
    let parsed = request("call add with a=2 b=3", true);
    let call = maybe_tool_call(&parsed, "call add with a=2 b=3").expect("call");
    assert_eq!(call.name, "add");
    assert!(call.arguments.contains("\"a\":2"));
    assert!(call.arguments.contains("\"b\":3"));
}

#[test]
fn tool_call_accepts_json_arguments_and_single_tool_action() {
    let parsed = request("use add({\"a\":7,\"b\":8})", true);
    let call = maybe_tool_call(&parsed, "use add({\"a\":7,\"b\":8})").expect("call");
    assert_eq!(call.arguments, "{\"a\":7,\"b\":8}");
    let single = parse(
        "{\"tools\":[{\"type\":\"function\",\"function\":{\"name\":\"echo\",\"parameters\":{\"type\":\"object\",\"properties\":{\"text\":{\"type\":\"string\"}}}}}]}",
    )
    .expect("json");
    let echo = maybe_tool_call(&single, "use echo text hello").expect("echo");
    assert_eq!(echo.arguments, "{\"text\":\"hello\"}");
}

#[test]
fn tool_turn_returns_tool_calls_and_handles_results() {
    let parsed = request("call add with a=1 b=2", true);
    let buffer = run_turn(&parsed, "call add with a=1 b=2");
    assert!(buffer.contains("tool_calls"));
    assert!(buffer.contains("\"name\":\"add\""));
    let result = parse(
        "{\"messages\":[{\"role\":\"user\",\"content\":\"hi\"},{\"role\":\"tool\",\"content\":\"42\"}]}",
    )
    .expect("json");
    let buffer = run_turn(&result, "hi");
    assert!(buffer.contains("Tool result: 42"));
}
