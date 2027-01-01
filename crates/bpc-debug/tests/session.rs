use bpc_debug::{RunOutcome, compile_debug, run_session};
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

fn run(program: &str, script: &str) -> (String, RunOutcome) {
    let compiled = compile_debug(program, "test.bplus").expect("compile");
    let buffer = SharedBuffer::default();
    let outcome = run_session(
        compiled,
        Box::new(Cursor::new(script.as_bytes().to_vec())),
        Box::new(buffer.clone()),
    )
    .expect("session");
    (buffer.text(), outcome)
}

#[test]
fn maps_source_lines_to_mir() {
    let compiled = compile_debug(PROGRAM, "test.bplus").expect("compile");
    let add = compiled
        .info
        .functions
        .iter()
        .find(|function| function.name == "add")
        .expect("add");
    let lines = add.blocks.iter().flatten().copied().collect::<Vec<_>>();
    assert!(lines.contains(&2), "{lines:?}");
    assert!(lines.contains(&3), "{lines:?}");
    let main = compiled
        .info
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main");
    let main_lines = main.blocks.iter().flatten().copied().collect::<Vec<_>>();
    assert!(main_lines.contains(&7), "{main_lines:?}");
    assert!(main_lines.contains(&8), "{main_lines:?}");
    assert!(main_lines.contains(&9), "{main_lines:?}");
    assert_eq!(main.params.len(), 0);
    assert_eq!(add.params.len(), 2);
    assert_eq!(add.params[0].name, "a");
}

#[test]
fn breakpoint_step_over_and_backtrace() {
    let (text, outcome) = run(PROGRAM, "b 2\nc\np a\nbt\nn\nn\nc\n");
    assert!(text.contains("breakpoint at line 2"), "{text}");
    assert!(
        text.contains("stopped at test.bplus:2 in add (depth 3)"),
        "{text}"
    );
    assert!(text.contains("Int(I64) a = 2 (0x2)"), "{text}");
    assert!(text.contains("#2 add (depth 3) at line 2"), "{text}");
    assert!(
        text.contains("stopped at test.bplus:3 in add (depth 3)"),
        "{text}"
    );
    assert!(
        text.contains("stopped at test.bplus:7 in main (depth 2)"),
        "{text}"
    );
    match outcome {
        RunOutcome::Finished { stdout } => {
            assert_eq!(String::from_utf8_lossy(&stdout).trim(), "20");
        }
        RunOutcome::Aborted => panic!("session aborted"),
    }
}

#[test]
fn finish_returns_to_caller() {
    let (text, _) = run(PROGRAM, "b 2\nc\nf\nq\n");
    assert!(
        text.contains("stopped at test.bplus:2 in add (depth 3)"),
        "{text}"
    );
    assert!(
        text.contains("stopped at test.bplus:7 in main (depth 2)"),
        "{text}"
    );
}

#[test]
fn quit_aborts_program() {
    let (_, outcome) = run(PROGRAM, "q\n");
    assert!(matches!(outcome, RunOutcome::Aborted));
}

#[test]
fn disassemble_and_registers() {
    let (text, _) = run(PROGRAM, "dis 2\nregs\nlocals\nq\n");
    assert!(text.contains("function main block 0"), "{text}");
    assert!(text.contains("$v0 Int(I64)"), "{text}");
    assert!(text.contains("no symbolic parameters"), "{text}");
}

#[test]
fn runtime_error_reports_source_location() {
    let compiled = compile_debug(FAILING, "test.bplus").expect("compile");
    let result = run_session(
        compiled,
        Box::new(Cursor::new(b"c\n".to_vec())),
        Box::new(SharedBuffer::default()),
    );
    let Err(error) = result else {
        panic!("expected runtime error");
    };
    assert!(error.contains("test.bplus:2:"), "{error}");
    assert!(error.contains("in main"), "{error}");
    assert!(error.contains("assertion failed"), "{error}");
}

#[test]
fn continue_without_breakpoints_runs_to_completion() {
    let (text, outcome) = run(PROGRAM, "c\n");
    assert!(text.contains("stopped at test.bplus:7 in main"), "{text}");
    match outcome {
        RunOutcome::Finished { stdout } => {
            assert_eq!(String::from_utf8_lossy(&stdout).trim(), "20");
        }
        RunOutcome::Aborted => panic!("session aborted"),
    }
}

#[test]
fn unknown_line_warns() {
    let (text, _) = run(PROGRAM, "b 5\nb 2\nbl\nq\n");
    assert!(
        text.contains("breakpoint at line 5 (no instruction maps here)"),
        "{text}"
    );
    assert!(text.contains("breakpoints: 2, 5"), "{text}");
}
