use std::path::PathBuf;
use std::process::Command;

const SOURCE: &str = "const COUNT_CEILING: i64 = 8\n\
const DOUBLE_FACTOR: i64 = 2\n\
const ADDEND: i64 = 3\n\
const OFFSET: i64 = 1\n\
fn double(value: i64) -> i64 { return value * DOUBLE_FACTOR }\n\
fn add(first: i64, second: i64) -> i64 { return first + second }\n\
fn fused(count: i64) -> i64 {\n\
    if count < 0 || count > COUNT_CEILING { return 0 }\n\
    let xs: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]\n\
    var ys: [8]i64 = [0, 0, 0, 0, 0, 0, 0, 0]\n\
    var zs: [8]i64 = [0, 0, 0, 0, 0, 0, 0, 0]\n\
    for i in 0..count { ys[i] = xs[i] * DOUBLE_FACTOR }\n\
    for j in 0..count { zs[j] = xs[j] + OFFSET }\n\
    var acc: i64 = 0\n\
    for k in 0..count { acc = acc + ys[k] + zs[k] }\n\
    return acc\n\
}\n\
fn main() {\n\
    print_i64(fused(8))\n\
    print_i64(fused(4))\n\
    print_i64(fused(0))\n\
    let first_pipe: i64 = 5 then double then add(ADDEND)\n\
    let second_pipe: i64 = 5 then add(ADDEND) then double\n\
    let third_pipe: i64 = 2 then double then add(OFFSET)\n\
    print_i64(first_pipe)\n\
    print_i64(second_pipe)\n\
    print_i64(third_pipe)\n\
}\n";

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bpc-stream-fusion-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn lower(source: &str, file: &str) -> bpc_mir::MirProgram {
    let parsed = match bpc_parser::load_program(source, file) {
        Ok(program) => program,
        Err(diagnostics) => panic!("parse failed: {diagnostics:?}"),
    };
    let resolution = match bpc_resolver::resolve_program(&parsed, file) {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match bpc_typecheck::check_program(&parsed, &resolution, file) {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {:?}", error.diagnostics()),
    };
    let analysis =
        match bpc_strict::check_strict_with_analysis(&parsed, &resolution, &checked, file) {
            Ok(analysis) => analysis,
            Err(error) => panic!("strict failed: {:?}", error.diagnostics()),
        };
    let hir = match bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        file,
        analysis.proven_indices(),
    ) {
        Ok(hir) => hir,
        Err(error) => panic!("hir failed: {:?}", error.diagnostics()),
    };
    let bir = match bpc_bir::lower_program(&hir, file) {
        Ok(bir) => bir,
        Err(error) => panic!("bir failed: {:?}", error.diagnostics()),
    };
    let mut mir = match bpc_mir::lower_program(&hir, &bir, file) {
        Ok(mir) => mir,
        Err(error) => panic!("mir failed: {:?}", error.diagnostics()),
    };
    bpc_mir::optimize_program(&mut mir);
    if let Err(error) = bpc_mir::verify_program(&mir, file) {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    mir
}

#[test]
fn stream_fusion_and_pipe_match_vm_and_native() {
    let dir = temp_dir();
    let path = dir.join("stream_fusion.bplus");
    std::fs::write(&path, SOURCE).expect("write source");
    let path_text = path.to_string_lossy().into_owned();
    let mir = lower(SOURCE, &path_text);
    let vm = match bpc_vm::run_program(&mir) {
        Ok(output) => String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
        Err(error) => panic!("vm failed: {error}"),
    };
    assert_eq!(vm, "116\n34\n0\n13\n16\n5\n");
    let native = Command::new(env!("CARGO_BIN_EXE_bpc"))
        .arg("run")
        .arg(&path)
        .output()
        .expect("run native");
    assert!(
        native.status.success(),
        "native failed: {}",
        String::from_utf8_lossy(&native.stderr)
    );
    let native_text = String::from_utf8_lossy(&native.stdout).replace("\r\n", "\n");
    assert_eq!(
        native_text, vm,
        "VM/native mismatch for stream fusion and pipes"
    );
    let formatted = Command::new(env!("CARGO_BIN_EXE_bpc"))
        .arg("fmt")
        .arg(&path)
        .output()
        .expect("run formatter");
    assert!(
        formatted.status.success(),
        "fmt failed: {}",
        String::from_utf8_lossy(&formatted.stderr)
    );
    let formatted_text = String::from_utf8_lossy(&formatted.stdout);
    assert!(formatted_text.contains("5 then double then add(ADDEND)"));
    assert!(formatted_text.contains("5 then add(ADDEND) then double"));
    let _ = std::fs::remove_dir_all(&dir);
}
