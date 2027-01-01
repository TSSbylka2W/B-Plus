use bpc_debug::{compile_debug, serve_dap};
use std::cell::RefCell;
use std::io::{Cursor, Write};
use std::rc::Rc;

const PROGRAM: &str = "fn add(a: i64, b: i64) -> i64 {\n    let sum = a + b\n    return sum\n}\n\nfn main() {\n    let x = add(2, 3)\n    let y = x * 4\n    print_i64(y)\n}\n";

const FAILING: &str = "fn main() {\n    assert(1 == 2)\n}\n";

#[derive(Clone, Default)]
struct SharedBuffer(Rc<RefCell<Vec<u8>>>);

impl Write for SharedBuffer {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl SharedBuffer {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.borrow()).into_owned()
    }
}

fn request(seq: i64, command: &str, arguments: &str) -> String {
    let body = format!(
        "{{\"seq\":{seq},\"type\":\"request\",\"command\":\"{command}\",\"arguments\":{arguments}}}"
    );
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

fn script() -> String {
    let mut out = String::new();
    out.push_str(&request(1, "initialize", "{}"));
    out.push_str(&request(2, "launch", "{}"));
    out.push_str(&request(
        3,
        "setBreakpoints",
        "{\"breakpoints\":[{\"line\":2},{\"line\":9}]}",
    ));
    out.push_str(&request(4, "configurationDone", "{}"));
    out.push_str(&request(5, "continue", "{}"));
    out.push_str(&request(6, "stackTrace", "{}"));
    out.push_str(&request(7, "scopes", "{\"frameId\":2}"));
    out.push_str(&request(8, "variables", "{\"variablesReference\":3}"));
    out.push_str(&request(9, "evaluate", "{\"expression\":\"a\"}"));
    out.push_str(&request(10, "next", "{}"));
    out.push_str(&request(11, "next", "{}"));
    out.push_str(&request(12, "continue", "{}"));
    out.push_str(&request(13, "continue", "{}"));
    out.push_str(&request(14, "disconnect", "{}"));
    out
}

fn exception_script() -> String {
    let mut out = String::new();
    out.push_str(&request(1, "initialize", "{}"));
    out.push_str(&request(2, "launch", "{}"));
    out.push_str(&request(3, "setBreakpoints", "{\"breakpoints\":[]}"));
    out.push_str(&request(4, "configurationDone", "{}"));
    out.push_str(&request(5, "continue", "{}"));
    out
}

#[test]
fn dap_reports_runtime_exception_with_location() {
    let program = compile_debug(FAILING, "test.bplus").expect("compile");
    let buffer = SharedBuffer::default();
    let result = serve_dap(
        program,
        Box::new(Cursor::new(exception_script().into_bytes())),
        Box::new(buffer.clone()),
    );
    let text = buffer.text();
    assert!(text.contains("\"reason\":\"exception\""), "{text}");
    assert!(text.contains("test.bplus:2:"), "{text}");
    let stopped = text.find("\"reason\":\"exception\"").expect("stopped");
    let terminated = text.find("\"event\":\"terminated\"").expect("terminated");
    assert!(stopped < terminated, "{text}");
    match result {
        Ok(_) => panic!("expected runtime error"),
        Err(error) => assert!(error.contains("test.bplus:2:"), "{error}"),
    }
}

#[test]
fn dap_session_steps_breakpoints_and_inspects() {
    let program = compile_debug(PROGRAM, "test.bplus").expect("compile");
    let buffer = SharedBuffer::default();
    let stdout = serve_dap(
        program,
        Box::new(Cursor::new(script().into_bytes())),
        Box::new(buffer.clone()),
    )
    .expect("serve");
    let text = buffer.text();
    assert!(text.contains("\"event\":\"initialized\""), "{text}");
    assert!(text.contains("\"reason\":\"entry\""), "{text}");
    assert!(text.contains("\"reason\":\"breakpoint\""), "{text}");
    assert!(text.contains("\"name\":\"add\""), "{text}");
    assert!(text.contains("\"name\":\"a\""), "{text}");
    assert!(text.contains("\"result\":\"2 (0x2)\""), "{text}");
    assert!(text.contains("\"event\":\"terminated\""), "{text}");
    assert!(text.contains("\"success\":true"), "{text}");
    assert_eq!(String::from_utf8_lossy(&stdout).trim(), "20");
}
