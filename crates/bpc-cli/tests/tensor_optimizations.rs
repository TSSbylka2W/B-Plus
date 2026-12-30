mod support;

use std::process::Command;
use support::{bpc, check_case, normalize, temp_dir};

const BILINEAR_SOURCE: &str = r"
struct Matrix2 {
    r0c0: i64,
    r0c1: i64,
    r1c0: i64,
    r1c1: i64,
}
fn mul2(left: Matrix2, right: Matrix2) -> i64 {
    let a00: i64 = left.r0c0
    let a01: i64 = left.r0c1
    let a10: i64 = left.r1c0
    let a11: i64 = left.r1c1
    let b00: i64 = right.r0c0
    let b01: i64 = right.r0c1
    let b10: i64 = right.r1c0
    let b11: i64 = right.r1c1
    let c00: i64 = a00 * b00 + a01 * b10
    let c01: i64 = a00 * b01 + a01 * b11
    let c10: i64 = a10 * b00 + a11 * b10
    let c11: i64 = a10 * b01 + a11 * b11
    return c00 + c01 + c10 + c11
}
fn main() {
    print_i64(mul2(Matrix2 { r0c0: 1, r0c1: 2, r1c0: 3, r1c1: 4 }, Matrix2 { r0c0: 5, r0c1: 6, r1c0: 7, r1c1: 8 }))
    print_i64(mul2(Matrix2 { r0c0: -3, r0c1: 7, r1c0: 11, r1c1: -13 }, Matrix2 { r0c0: 17, r0c1: 19, r1c0: -23, r1c1: 29 }))
}
";

const SPARSE_DOT_SOURCE: &str = r"
fn dot_sparse(values: &[8]i64, weights: &[8]i64) -> i64 {
    var acc: i64 = 0
    var i: i64 = 0
    while i < 8 {
        let current_value: i64 = values[i]
        if current_value != 0 {
            acc += current_value * weights[i]
        }
        i += 1
    }
    return acc
}
fn main() {
    let values: [8]i64 = [1, 0, 2, 0, 0, 3, 0, 4]
    let weights: [8]i64 = [10, 20, 30, 40, 50, 60, 70, 80]
    print_i64(dot_sparse(values: &values, weights: &weights))
}
";

const MERGE_JOIN_SOURCE: &str = r"
fn merge_join(left_keys: &[8]i64, right_keys: &[8]i64, left_weights: &[8]i64, right_weights: &[8]i64) -> i64 {
    var i: i64 = 0
    var j: i64 = 0
    var acc: i64 = 0
    while i < 8 && j < 8 {
        let left_value: i64 = left_keys[i]
        let right_value: i64 = right_keys[j]
        if left_value < right_value {
            i += 1
        } else if left_value > right_value {
            j += 1
        } else {
            acc += left_weights[i] * right_weights[j]
            i += 1
            j += 1
        }
    }
    return acc
}
fn main() {
    let left_keys: [8]i64 = [1, 3, 5, 7, 9, 11, 13, 15]
    let right_keys: [8]i64 = [2, 3, 6, 7, 10, 11, 14, 15]
    let left_weights: [8]i64 = [1, 2, 3, 4, 5, 6, 7, 8]
    let right_weights: [8]i64 = [8, 7, 6, 5, 4, 3, 2, 1]
    print_i64(merge_join(left_keys: &left_keys, right_keys: &right_keys, left_weights: &left_weights, right_weights: &right_weights))
}
";

const FIELD_POINTER_SOURCE: &str = r"
const POINTER_LAST_INDEX: i64 = 3
struct View {
    pointer: *i64,
    tag: i64,
}
fn main() {
    var values: [4]i64 = [11, 22, 33, 44]
    var view: View = View { pointer: (&mut values[0]) as *i64, tag: 9 }
    print_i64(view.pointer[0])
    print_i64(view.pointer[1])
    view.pointer[2] = 77
    print_i64(values[2])
    let pointer_copy: *i64 = view.pointer
    print_i64(pointer_copy[POINTER_LAST_INDEX])
}
";

fn ir_text(name: &str, source: &str) -> String {
    let dir = temp_dir(&format!("{name}-ir"));
    let path = dir.join("case.bplus");
    std::fs::write(&path, source).expect("write source");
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
