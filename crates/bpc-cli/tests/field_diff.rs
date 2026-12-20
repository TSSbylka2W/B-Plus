use std::path::PathBuf;
use std::process::Command;

fn bpc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bpc"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bpc-field-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

const FIELD_SOURCE: &str = "field Header : Bytes<16> {\n\
    kind: u16 @ 0\n\
    len: u16 @ 2\n\
    payload: u64 @ 8\n\
}\n\
fn total(header: view Header) -> i64 {\n\
    return ((*header).kind as i64) + ((*header).len as i64) + ((*header).payload as i64)\n\
}\n\
fn main() {\n\
    var raw: [16]u8 = [1, 0, 2, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0]\n\
    let header: view Header = (&mut raw) as view Header\n\
    print_i64(total(header))\n\
    print_i64(sizeof(Header))\n\
    print_i64(raw[0] as i64 + raw[8] as i64)\n\
}\n";

#[test]
fn vm_native_and_llvm_agree_on_field_views() {
    let dir = temp_dir("view");
    let path = dir.join("case.bplus");
    std::fs::write(&path, FIELD_SOURCE).expect("write source");
    let path_text = path.to_string_lossy().into_owned();
    let parsed = bpc_parser::load_program(FIELD_SOURCE, &path_text).expect("parse");
    let resolution = bpc_resolver::resolve_program(&parsed, &path_text).expect("resolve");
    let checked = bpc_typecheck::check_program(&parsed, &resolution, &path_text).expect("check");
    let analysis =
        bpc_strict::check_strict_with_analysis(&parsed, &resolution, &checked, &path_text)
            .expect("strict");
    let hir = bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        &path_text,
        analysis.proven_indices(),
    )
    .expect("hir");
    let bir = bpc_bir::lower_program(&hir, &path_text).expect("bir");
    let mut mir = bpc_mir::lower_program(&hir, &bir, &path_text).expect("mir");
    bpc_mir::optimize_program(&mut mir);
    bpc_mir::verify_program(&mir, &path_text).expect("verify");
    let vm = normalize(&String::from_utf8_lossy(
        &bpc_vm::run_program(&mir).expect("vm").stdout,
    ));
    assert_eq!(vm, "10\n16\n8\n");
    let native = bpc()
        .arg("run")
        .arg(&path)
        .output()
        .expect("run native backend");
    assert!(native.status.success());
    assert_eq!(normalize(&String::from_utf8_lossy(&native.stdout)), vm);
    let ir = bpc()
        .args(["emit-llvm", &path_text])
        .output()
        .expect("emit llvm ir");
    assert!(ir.status.success());
    if bpc_llvm::clang_available() {
        let llvm = bpc()
            .args(["run", "--backend", "llvm", &path_text])
            .output()
            .expect("run llvm backend");
        assert!(llvm.status.success());
        assert_eq!(normalize(&String::from_utf8_lossy(&llvm.stdout)), vm);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
