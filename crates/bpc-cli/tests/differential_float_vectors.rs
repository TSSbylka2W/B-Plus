mod support;

use support::{bpc, check_case, temp_dir};

const FLOAT_VECTOR_SOURCE: &str = "const TWO_VECTOR: f32x8 = [2.0 as f32, 2.0 as f32, 2.0 as f32, 2.0 as f32, 2.0 as f32, 2.0 as f32, 2.0 as f32, 2.0 as f32] as f32x8\n\
fn mix(left: Aligned<64, f32x8>, right: Aligned<64, f32x8>) -> Aligned<64, f32x8> {\n\
    return (left + right) * right - left / TWO_VECTOR\n\
}\n\
fn scale(left: Aligned<64, f64x4>, right: Aligned<64, f64x4>) -> Aligned<64, f64x4> {\n\
    return left * right + left\n\
}\n\
fn main() {\n\
    let left_f32: Aligned<64, [8]f32> = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]\n\
    let right_f32: Aligned<64, [8]f32> = [2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0]\n\
    let expected_f32: Aligned<64, [8]f32> = [5.5, 7.0, 8.5, 10.0, 11.5, 13.0, 14.5, 16.0]\n\
    let mixed: Aligned<64, [8]f32> = mix(left: left_f32 as Aligned<64, f32x8>, right: right_f32 as Aligned<64, f32x8>) as Aligned<64, [8]f32>\n\
    print_bool((mixed as Aligned<64, f32x8>) == (expected_f32 as Aligned<64, f32x8>))\n\
    print_bool((left_f32 as Aligned<64, f32x8>) == (right_f32 as Aligned<64, f32x8>))\n\
    let negated: Aligned<64, [8]f32> = (-(left_f32 as Aligned<64, f32x8>)) as Aligned<64, [8]f32>\n\
    print_bool(negated[0] == -1.0)\n\
    print_bool((left_f32 as Aligned<64, f32x8>) == (left_f32 as Aligned<64, f32x8>))\n\
    let left_f64: Aligned<64, [4]f64> = [1.0, 2.0, 3.0, 4.0]\n\
    let right_f64: Aligned<64, [4]f64> = [0.5, 0.5, 0.5, 0.5]\n\
    let scaled: Aligned<64, [4]f64> = scale(left: left_f64 as Aligned<64, f64x4>, right: right_f64 as Aligned<64, f64x4>) as Aligned<64, [4]f64>\n\
    print_bool(scaled[0] == 1.5)\n\
    print_bool((left_f64 as Aligned<64, f64x4>) != (right_f64 as Aligned<64, f64x4>))\n\
}\n";

const EXPECTED_OUTPUT: &str = "true\nfalse\ntrue\ntrue\ntrue\ntrue\n";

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
    std::fs::write(&path, FLOAT_VECTOR_SOURCE).expect("write float vector source");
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
