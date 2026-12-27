mod support;

use std::process::Command;
use support::{bpc, check_case, normalize, temp_dir};

const BILINEAR_SOURCE: &str = r"
fn mul2(a00: i64, a01: i64, a10: i64, a11: i64, b00: i64, b01: i64, b10: i64, b11: i64) -> i64 {
    let c00: i64 = a00 * b00 + a01 * b10
    let c01: i64 = a00 * b01 + a01 * b11
    let c10: i64 = a10 * b00 + a11 * b10
    let c11: i64 = a10 * b01 + a11 * b11
    return c00 + c01 + c10 + c11
}
fn main() {
    print_i64(mul2(1, 2, 3, 4, 5, 6, 7, 8))
    print_i64(mul2(-3, 7, 11, -13, 17, 19, -23, 29))
}
";

const SPARSE_DOT_SOURCE: &str = r"
fn dot_sparse(a: [8]i64, x: [8]i64) -> i64 {
    var acc: i64 = 0
    var i: i64 = 0
    while i < 8 {
        if a[i] != 0 {
            acc += a[i] * x[i]
        }
        i += 1
    }
    return acc
}
fn main() {
    var a: [8]i64 = [1, 0, 2, 0, 0, 3, 0, 4]
    var x: [8]i64 = [10, 20, 30, 40, 50, 60, 70, 80]
    print_i64(dot_sparse(a, x))
}
";

const MERGE_JOIN_SOURCE: &str = r"
fn merge_join(a: [8]i64, b: [8]i64, av: [8]i64, bv: [8]i64) -> i64 {
    var i: i64 = 0
    var j: i64 = 0
    var acc: i64 = 0
    while i < 8 && j < 8 {
        if a[i] < b[j] {
            i += 1
        } else if a[i] > b[j] {
            j += 1
        } else {
            acc += av[i] * bv[j]
            i += 1
            j += 1
        }
    }
    return acc
}
fn main() {
    var a: [8]i64 = [1, 3, 5, 7, 9, 11, 13, 15]
    var b: [8]i64 = [2, 3, 6, 7, 10, 11, 14, 15]
    var av: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]
    var bv: [8]i64 = [8, 7, 6, 5, 4, 3, 2, 1]
    print_i64(merge_join(a, b, av, bv))
}
";

const FIELD_POINTER_SOURCE: &str = r"
struct View {
    p: *i64,
    tag: i64,
}
fn main() {
    var arr: [4]i64 = [11, 22, 33, 44]
    var v: View = View { p: (&mut arr[0]) as *i64, tag: 9 }
    print_i64(v.p[0])
    print_i64(v.p[1])
    v.p[2] = 77
    print_i64(arr[2])
    let q: *i64 = v.p
    print_i64(q[3])
}
";

fn ir_text(name: &str, source: &str) -> String {
    let dir = temp_dir(&format!("{name}-ir"));
    let path = dir.join("case.bplus");
    std::fs::write(&path, support::legacy_source(source)).expect("write source");
    let output = bpc().arg("ir").arg(&path).output().expect("run bpc ir");
    assert!(
        output.status.success(),
        "bpc ir failed for {name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    text
}

fn function_text<'a>(ir: &'a str, name: &str) -> &'a str {
    ir.split("\nfn ")
        .find(|part| {
            part.lines()
                .next()
                .is_some_and(|line| line.contains(&format!(" {name} ")))
        })
        .unwrap_or("")
}

#[test]
fn bilinear_and_sparse_passes_rewrite_and_match_backends() {
    let bilinear = check_case("bilinear", BILINEAR_SOURCE);
    assert_eq!(bilinear, "134\n252\n");
    let bilinear_ir = ir_text("bilinear", BILINEAR_SOURCE);
    let mul2 = function_text(&bilinear_ir, "mul2");
    assert_eq!(
        mul2.matches("op: Multiply").count(),
        7,
        "strassen rewrite missing"
    );
    assert!(
        mul2.contains("op: Subtract"),
        "strassen differences missing"
    );

    let dot = check_case("sparse-dot", SPARSE_DOT_SOURCE);
    assert_eq!(dot, "570\n");
    let dot_ir = ir_text("sparse-dot", SPARSE_DOT_SOURCE);
    let dot_fn = function_text(&dot_ir, "dot_sparse");
    assert_eq!(
        dot_fn.matches("Load {").count(),
        2,
        "sparse guard reload left"
    );

    let merge = check_case("merge-join", MERGE_JOIN_SOURCE);
    assert_eq!(merge, "60\n");
    let merge_ir = ir_text("merge-join", MERGE_JOIN_SOURCE);
    let merge_fn = function_text(&merge_ir, "merge_join");
    assert_eq!(
        merge_fn.matches("Load {").count(),
        4,
        "merge guard reload left"
    );
}

#[test]
fn pointer_field_index_reads_and_writes_are_dereferenced() {
    let output = check_case("field-pointer-index", FIELD_POINTER_SOURCE);
    assert_eq!(output, "11\n22\n77\n44\n");
}

#[test]
fn sparse_stdlib_example_matches_vm_native_and_llvm() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repo root")
        .to_path_buf();
    let example = root.join("examples").join("sparse.bplus");
    let vm = bpc()
        .arg("run")
        .arg(&example)
        .output()
        .expect("run sparse example");
    assert!(
        vm.status.success(),
        "{}",
        String::from_utf8_lossy(&vm.stderr)
    );
    let expected = normalize(&String::from_utf8_lossy(&vm.stdout));
    assert_eq!(
        expected,
        "6\n6\n11\ntrue\n1\n7\n2\n8\n9\n3\n0\n5\n5\n2\n3\n6\ntrue\n12\n37\n52\ntrue\n77\n25\n21\n6\ntrue\n9\n0\n12\n0\n33\n0\n5\n36\n10\n5\n7\n1\n2\n3\n4\n0\n0\n7\n0\ntrue\n28\n0\n"
    );
    let dir = temp_dir("sparse-example");
    let exe = dir.join(format!("sparse{}", std::env::consts::EXE_SUFFIX));
    let build = bpc()
        .args(["build"])
        .arg(&example)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("build sparse example");
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let native = Command::new(&exe).output().expect("run sparse native");
    assert!(native.status.success());
    assert_eq!(
        normalize(&String::from_utf8_lossy(&native.stdout)),
        expected
    );
    if bpc_llvm::clang_available() {
        let llvm = bpc()
            .args(["run", "--backend", "llvm"])
            .arg(&example)
            .output()
            .expect("run sparse llvm");
        assert!(
            llvm.status.success(),
            "{}",
            String::from_utf8_lossy(&llvm.stderr)
        );
        assert_eq!(normalize(&String::from_utf8_lossy(&llvm.stdout)), expected);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
