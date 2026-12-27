mod support;

use support::{bpc, check_case, legacy_source, temp_dir};

const FLOAT_VECTOR_SOURCE: &str = "fn mix(a: f32x8, b: f32x8) -> f32x8 {\n\
    return (a + b) * b - a / b\n\
}\n\
fn scale(a: f64x4, b: f64x4) -> f64x4 {\n\
    return a * b + a\n\
}\n\
fn main() {\n\
    let a: [8]f32 = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]\n\
    let b: [8]f32 = [2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0]\n\
    let r: [8]f32 = mix(a as f32x8, b as f32x8) as [8]f32\n\
    print_i64(r[0] as i64)\n\
    print_i64(r[7] as i64)\n\
    let n: [8]f32 = (-(a as f32x8)) as [8]f32\n\
    print_i64(n[0] as i64)\n\
    print_bool((a as f32x8) == (a as f32x8))\n\
    print_bool((a as f32x8) != (b as f32x8))\n\
    let c: [4]f64 = [1.0, 2.0, 3.0, 4.0]\n\
    let d: [4]f64 = [0.5, 0.5, 0.5, 0.5]\n\
    let e: [4]f64 = scale(c as f64x4, d as f64x4) as [4]f64\n\
    print_i64(e[0] as i64)\n\
    print_i64(e[3] as i64)\n\
    print_bool((c as f64x4) == (c as f64x4))\n\
    print_bool((c as f64x4) != (d as f64x4))\n\
}\n";

const EXPECTED_OUTPUT: &str = "5\n16\n-1\ntrue\ntrue\n1\n6\ntrue\ntrue\n";

const LLVM_MARKERS: [&str; 11] = [
    "<8 x float>",
    "<4 x double>",
    "fadd contract reassoc <8 x float>",
    "fsub contract reassoc <8 x float>",
    "fmul contract reassoc <8 x float>",
    "fdiv contract reassoc <8 x float>",
    "fmul contract reassoc <4 x double>",
    "fadd contract reassoc <4 x double>",
    "fneg <8 x float>",
    "fcmp oeq <8 x float>",
    "fcmp oeq <4 x double>",
];

#[test]
fn vm_native_and_llvm_agree_on_float_vectors_and_fma_contract() {
    let vm = check_case("float_vectors", FLOAT_VECTOR_SOURCE);
    assert_eq!(vm, EXPECTED_OUTPUT, "unexpected float vector output");
    let dir = temp_dir("float-vectors-ir");
    let path = dir.join("float_vectors.bplus");
    std::fs::write(&path, legacy_source(FLOAT_VECTOR_SOURCE)).expect("write float vector source");
    let path_text = path.to_string_lossy().into_owned();
    let ir = bpc()
        .args(["emit-llvm", &path_text])
        .output()
        .expect("emit llvm ir");
    assert!(ir.status.success(), "emit-llvm failed");
    let text = String::from_utf8_lossy(&ir.stdout);
    for marker in LLVM_MARKERS {
        assert!(text.contains(marker), "llvm ir missing `{marker}`");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
