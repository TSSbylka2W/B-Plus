use std::path::PathBuf;
use std::process::Command;

const WIDE_COPY_SOURCE: &str = include_str!("fixtures/wide_copy.bplus");

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bpc-vector-copy-{}", std::process::id()));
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
fn wide_vector_slot_copies_match_vm_and_native() {
    let dir = temp_dir();
    let path = dir.join("wide_copy.bplus");
    std::fs::write(&path, WIDE_COPY_SOURCE).expect("write source");
    let path_text = path.to_string_lossy().into_owned();
    let mir = lower(WIDE_COPY_SOURCE, &path_text);
    let vm = match bpc_vm::run_program(&mir) {
        Ok(output) => output,
        Err(error) => panic!("vm failed: {error}"),
    };
    let vm_text = String::from_utf8_lossy(&vm.stdout).replace("\r\n", "\n");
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
    assert_eq!(native_text, vm_text, "VM/native mismatch for wide copies");
    let ir = Command::new(env!("CARGO_BIN_EXE_bpc"))
        .args(["emit-llvm", &path_text])
        .output()
        .expect("emit llvm ir");
    assert!(ir.status.success());
    let _ = std::fs::remove_dir_all(&dir);
}
