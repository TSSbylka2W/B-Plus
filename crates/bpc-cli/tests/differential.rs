use std::path::PathBuf;
use std::process::Command;

fn bpc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bpc"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bpc-diff-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn lower_to_mir(source: &str, file: &str) -> bpc_mir::MirProgram {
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

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn check_case(name: &str, source: &str) {
    let dir = temp_dir(name);
    let path = dir.join("case.bplus");
    std::fs::write(&path, source).expect("write source");
    let path_text = path.to_string_lossy().into_owned();
    let mir = lower_to_mir(source, &path_text);
    let vm = match bpc_vm::run_program(&mir) {
        Ok(output) => normalize(&String::from_utf8_lossy(&output.stdout)),
        Err(error) => panic!("vm failed: {error}"),
    };
    assert!(!vm.is_empty(), "case `{name}` produced no output");
    let native = bpc()
        .arg("run")
        .arg(&path)
        .output()
        .expect("run native backend");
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
}

#[test]
fn vm_native_and_llvm_agree_on_arithmetic_calls_and_state() {
    let cases = [
        (
            "stack_args",
            "fn sum10(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64, h: i64, i: i64, j: i64) -> i64 {\n\
             return a + b * 2 + c * 3 + d * 4 + e * 5 + f * 6 + g * 7 + h * 8 + i * 9 + j * 10\n\
             }\n\
             fn main() {\n\
             print_i64(sum10(1, 2, 3, 4, 5, 6, 7, 8, 9, 10))\n\
             let x: i64 = 11\n\
             print_i64(sum10(x, x + 1, x + 2, x + 3, x + 4, x + 5, x + 6, x + 7, x + 8, x + 9))\n\
             }\n",
        ),
        (
            "spills_and_divisions",
            "fn mix(a: i64, b: i64) -> i64 {\n\
             let p: i64 = (a + b) * (a - b) + (a * b) / 3\n\
             let q: i64 = (-a) / 7 + (-b) % 5\n\
             let r: i64 = a * 13 + b * 17 + p * 3 + q * 11\n\
             let s: i64 = (r + a * 2 + b * 4) * (p - q) + r / 9\n\
             return s\n\
             }\n\
             fn main() {\n\
             var total: i64 = 0\n\
             var i: i64 = -5\n\
             while i <= 5 {\n\
             total += mix(i * 7, i * 11 + 3)\n\
             i += 1\n\
             }\n\
             print_i64(total)\n\
             print_i64((-7) / 2)\n\
             print_i64((-7) % 2)\n\
             }\n",
        ),
        (
            "arrays_and_pointers",
            "fn bump(p: *i64, v: i64) {\n\
             *p = *p + v\n\
             }\n\
             fn main() {\n\
             var xs: [6]i64 = [3, 1, 4, 1, 5, 9]\n\
             var acc: i64 = 0\n\
             var i: i64 = 0\n\
             while i < 6 {\n\
             bump((&mut xs[i]) as *i64, i * 2)\n\
             acc = acc * 3 + xs[i]\n\
             i += 1\n\
             }\n\
             print_i64(acc)\n\
             }\n",
        ),
        (
            "plan_machine",
            "state Idle {\n\
             var count: i64[0..16] = 0\n\
             entry { print(\"idle\\n\") }\n\
             on start -> Running { count = 0 }\n\
             }\n\
             state Running {\n\
             var count: i64[0..16] = 0\n\
             on tick [count < 3] -> Self {\n\
             print_i64(count)\n\
             count += 1\n\
             }\n\
             on stop -> Idle { }\n\
             }\n\
             fire start\n\
             fire tick\n\
             fire tick\n\
             fire tick\n\
             fire tick\n\
             fire stop\n\
             fn main() { print(\"done\\n\") }\n",
        ),
    ];
    for (name, source) in cases {
        check_case(name, source);
    }
}
