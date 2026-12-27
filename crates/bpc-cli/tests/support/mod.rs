use std::path::PathBuf;
use std::process::Command;

pub fn bpc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bpc"))
}

pub fn temp_dir(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let dir = root.join(format!("bpc-diff-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

pub fn lower_to_mir(source: &str, file: &str) -> bpc_mir::MirProgram {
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

pub fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

pub fn legacy_source(source: &str) -> String {
    if source.contains("allow_legacy_style") {
        source.to_owned()
    } else {
        format!("#![allow_legacy_style]\n{source}")
    }
}

pub fn check_case(name: &str, source: &str) -> String {
    let dir = temp_dir(name);
    let path = dir.join("case.bplus");
    std::fs::write(&path, legacy_source(source)).expect("write source");
    let path_text = path.to_string_lossy().into_owned();
    let mir = lower_to_mir(source, &path_text);
    let vm = match bpc_vm::run_program(&mir) {
        Ok(output) => normalize(&String::from_utf8_lossy(&output.stdout)),
        Err(error) => panic!("vm failed: {error}"),
    };
    assert!(!vm.is_empty(), "case `{name}` produced no output");
    let exe = dir.join(format!("case{}", std::env::consts::EXE_SUFFIX));
    let build = bpc()
        .arg("build")
        .arg(&path)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("build native backend");
    assert!(
        build.status.success(),
        "native build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let native = Command::new(&exe).output().expect("run native backend");
    assert!(
        native.status.success(),
        "native failed: {}",
        String::from_utf8_lossy(&native.stderr)
    );
    let native_out = normalize(&String::from_utf8_lossy(&native.stdout));
    assert_eq!(native_out, vm, "VM/native mismatch for `{name}`");
    let ir = bpc()
        .args(["emit-llvm", &path_text])
        .output()
        .expect("emit llvm ir");
    assert!(
        ir.status.success(),
        "emit-llvm failed: {}",
        String::from_utf8_lossy(&ir.stderr)
    );
    let text = String::from_utf8_lossy(&ir.stdout);
    assert!(
        text.contains("define "),
        "llvm ir missing define for `{name}`"
    );
    if bpc_llvm::clang_available() {
        let llvm = bpc()
            .args(["run", "--backend", "llvm", &path_text])
            .output()
            .expect("run llvm backend");
        assert!(
            llvm.status.success(),
            "llvm failed: {}",
            String::from_utf8_lossy(&llvm.stderr)
        );
        let llvm_out = normalize(&String::from_utf8_lossy(&llvm.stdout));
        assert_eq!(llvm_out, vm, "VM/LLVM mismatch for `{name}`");
    }
    let _ = std::fs::remove_dir_all(&dir);
    vm
}
