use crate::compile_pe;
use crate::runtime::ARITH_MESSAGE;
#[cfg(windows)]
use std::io::Write;
#[cfg(windows)]
use std::process::{Command, Stdio};

fn lower(source: &str, file: &str) -> bpc_mir::MirProgram {
    let parsed = match bpc_parser::parse_program(source, file) {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {error}"),
    };
    let resolution = match bpc_resolver::resolve_program(&parsed, file) {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {error}"),
    };
    let checked = match bpc_typecheck::check_program(&parsed, &resolution, file) {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {error}"),
    };
    let hir = match bpc_hir::lower_program(&parsed, &resolution, &checked, file) {
        Ok(hir) => hir,
        Err(error) => panic!("hir lowering failed: {error}"),
    };
    let bir = match bpc_bir::lower_program(&hir, file) {
        Ok(bir) => bir,
        Err(error) => panic!("bir lowering failed: {error}"),
    };
    match bpc_mir::lower_program(&hir, &bir, file) {
        Ok(mir) => mir,
        Err(error) => panic!("mir lowering failed: {error}"),
    }
}

fn compile_windows(source: &str) -> Vec<u8> {
    let program = lower(source, "test.bplus");
    match compile_pe(&program) {
        Ok(image) => image,
        Err(error) => panic!("backend failed: {error}"),
    }
}

#[test]
fn pe_image_includes_checked_division_abort_message() {
    let source = "fn main() {\n let a: i64 = read_i64()\n let b: i64 = read_i64()\n print_i64(a / b)\n print_i64(a % b)\n print_i64(a)\n}\n";
    let image = compile_windows(source);
    assert_eq!(image.get(..2), Some(b"MZ".as_slice()));
    let present = image
        .windows(ARITH_MESSAGE.len())
        .any(|window| window == ARITH_MESSAGE);
    assert!(present, "division abort diagnostic missing from PE");
}

#[cfg(windows)]
#[test]
fn runtime_division_with_proven_nonzero_divisor_matches() {
    let source = "fn main() {\n let x: i64 = read_i64()\n let d: i64 = (x & 7) + 1\n print_i64(x / d)\n print_i64(x % d)\n}\n";
    let image = compile_windows(source);
    let path = std::env::temp_dir().join(format!("bpc-div-proof-{}.exe", std::process::id()));
    if let Err(error) = std::fs::write(&path, &image) {
        panic!("write exe failed: {error}");
    }
    let child = Command::new(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => panic!("spawn failed: {error}"),
    };
    if let Some(mut stdin) = child.stdin.take()
        && let Err(error) = stdin.write_all(b"100\n")
    {
        panic!("write stdin failed: {error}");
    }
    let output = match child.wait_with_output() {
        Ok(output) => output,
        Err(error) => panic!("wait failed: {error}"),
    };
    let _ = std::fs::remove_file(&path);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout.trim(), "20\n0");
}

#[cfg(windows)]
#[test]
fn runtime_division_by_zero_aborts_with_exit_134() {
    let source =
        "fn main() {\n let a: i64 = read_i64()\n let b: i64 = read_i64()\n print_i64(a / b)\n}\n";
    let image = compile_windows(source);
    let path = std::env::temp_dir().join(format!("bpc-div-zero-{}.exe", std::process::id()));
    if let Err(error) = std::fs::write(&path, &image) {
        panic!("write exe failed: {error}");
    }
    let child = Command::new(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => panic!("spawn failed: {error}"),
    };
    if let Some(mut stdin) = child.stdin.take()
        && let Err(error) = stdin.write_all(b"10\n0\n")
    {
        panic!("write stdin failed: {error}");
    }
    let output = match child.wait_with_output() {
        Ok(output) => output,
        Err(error) => panic!("wait failed: {error}"),
    };
    let _ = std::fs::remove_file(&path);
    assert_eq!(output.status.code(), Some(134));
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("division by zero"), "{err}");
}

#[cfg(windows)]
#[test]
fn runtime_remainder_by_zero_aborts_with_exit_134() {
    let source =
        "fn main() {\n let a: i64 = read_i64()\n let b: i64 = read_i64()\n print_i64(a % b)\n}\n";
    let image = compile_windows(source);
    let path = std::env::temp_dir().join(format!("bpc-rem-zero-{}.exe", std::process::id()));
    if let Err(error) = std::fs::write(&path, &image) {
        panic!("write exe failed: {error}");
    }
    let child = Command::new(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => panic!("spawn failed: {error}"),
    };
    if let Some(mut stdin) = child.stdin.take()
        && let Err(error) = stdin.write_all(b"10\n0\n")
    {
        panic!("write stdin failed: {error}");
    }
    let output = match child.wait_with_output() {
        Ok(output) => output,
        Err(error) => panic!("wait failed: {error}"),
    };
    let _ = std::fs::remove_file(&path);
    assert_eq!(output.status.code(), Some(134));
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("division by zero"), "{err}");
}
