mod support;

use bpc_hir::AlgebraMode;
use support::{bpc, check_case, lower_to_mir, temp_dir};

const BENCH: &str = include_str!("../../../examples/neuro_algebra_bench.bplus");

const META_SOURCE: &str = "soma detect(x: i64) -> bool {\n\
    if x > 0 { return true }\n\
    return false\n\
    }\n\
    #[plastic]\n\
    fn sat(left: Aligned<64, BitPlane<256>>, right: Aligned<64, BitPlane<256>>) -> Aligned<64, BitPlane<256>> {\n\
    return left + right\n\
    }\n\
    #[algebra(tropical)]\n\
    fn tmax(left: Aligned<64, i32x8>, right: Aligned<64, i32x8>) -> Aligned<64, i32x8> {\n\
    return left + right\n\
    }\n\
    #[algebra(galois)]\n\
    fn gadd(left: Aligned<64, u32x8>, right: Aligned<64, u32x8>) -> Aligned<64, u32x8> {\n\
    return left + right\n\
    }\n\
    fn main() {\n\
    let x: bool = detect(1)\n\
    print_bool(x)\n\
    }\n";

const AXIOM_SOURCE: &str = "#[total]\n\
    fn inc(x: i64) -> i64 requires(x >= 0) ensures(result == x + 1) {\n\
    return x + 1\n\
    }\n\
    #[total]\n\
    fn dbl(y: i64) -> i64 requires(y > 0) ensures(result == y * 2) {\n\
    return y * 2\n\
    }\n\
    #[total]\n\
    fn trim(z: i64) -> i64 requires(z >= 0) ensures(result == z - 3) {\n\
    return z - 3\n\
    }\n";

#[test]
fn neuro_algebra_bench_matches_across_backends() {
    let output = check_case("neuro_algebra_bench", BENCH);
    assert_eq!(output, "255\n0\ntrue\n35\n1\n");
}

#[test]
fn neuro_algebra_metadata_propagates_to_mir() {
    let program = lower_to_mir(META_SOURCE, "neuro_meta.bplus");
    let soma = program
        .functions
        .iter()
        .find(|function| function.name == "detect");
    assert!(
        soma.is_some_and(
            |function| function.neuro_flags.neuro() && function.algebra == AlgebraMode::None
        ),
        "soma metadata missing"
    );
    let plastic = program
        .functions
        .iter()
        .find(|function| function.name == "sat");
    assert!(
        plastic.is_some_and(|function| function.neuro_flags.plastic()
            && !function.neuro_flags.neuro()),
        "plastic metadata missing"
    );
    let tropical = program
        .functions
        .iter()
        .find(|function| function.name == "tmax");
    assert!(
        tropical.is_some_and(|function| function.algebra == AlgebraMode::Tropical),
        "tropical metadata missing"
    );
    let galois = program
        .functions
        .iter()
        .find(|function| function.name == "gadd");
    assert!(
        galois.is_some_and(|function| function.algebra == AlgebraMode::Galois),
        "galois metadata missing"
    );
}

#[test]
fn neuro_algebra_bench_codegen_is_bounds_free_and_vectorized() {
    let dir = temp_dir("neuro-algebra-codegen");
    let path = dir.join("bench.bplus");
    std::fs::write(&path, BENCH).expect("write bench source");
    let path_text = path.to_string_lossy().into_owned();
    let mir = bpc().args(["ir", &path_text]).output().expect("dump mir");
    assert!(
        mir.status.success(),
        "mir dump failed: {}",
        String::from_utf8_lossy(&mir.stderr)
    );
    let mir_text = String::from_utf8_lossy(&mir.stdout);
    assert!(
        !mir_text.contains("BoundsCheck"),
        "runtime bounds check remained in optimized MIR"
    );
    for kind in ["SaturatingAdd", "SaturatingSubtract", "Max", "GaloisAdd"] {
        assert!(
            mir_text.contains(kind),
            "missing `{kind}` SIMD lowering in MIR"
        );
    }
    let ir = bpc()
        .args(["emit-llvm", &path_text])
        .output()
        .expect("emit llvm ir");
    assert!(
        ir.status.success(),
        "emit-llvm failed: {}",
        String::from_utf8_lossy(&ir.stderr)
    );
    let ir_text = String::from_utf8_lossy(&ir.stdout);
    assert!(
        ir_text.contains("@llvm.uadd.sat.v32i8"),
        "missing saturating add intrinsic"
    );
    assert!(
        ir_text.contains("@llvm.usub.sat.v32i8"),
        "missing saturating sub intrinsic"
    );
    assert!(
        ir_text.contains("@llvm.smax.v8i32"),
        "missing tropical max intrinsic"
    );
    assert!(ir_text.contains("+avx2"), "missing AVX2 target feature");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn synth_cli_collects_axioms_and_deduces() {
    let dir = temp_dir("synth-cli");
    let source = dir.join("axioms.bplus");
    let database = dir.join("out.bpc-axioms");
    std::fs::write(&source, AXIOM_SOURCE).expect("write axiom source");
    let axioms = bpc()
        .arg("synth")
        .arg("axioms")
        .arg(&source)
        .arg("-o")
        .arg(&database)
        .output()
        .expect("run synth axioms");
    assert!(
        axioms.status.success(),
        "synth axioms failed: {}",
        String::from_utf8_lossy(&axioms.stderr)
    );
    assert!(database.is_file());
    let deduce = bpc()
        .arg("synth")
        .arg("deduce")
        .arg(&source)
        .arg("--goal")
        .arg("result == ((x + 1) * 2) - 3")
        .arg("--param")
        .arg("x:i64")
        .arg("--require")
        .arg("x >= 0")
        .output()
        .expect("run synth deduce");
    assert!(
        deduce.status.success(),
        "synth deduce failed: {}",
        String::from_utf8_lossy(&deduce.stderr)
    );
    let stdout = String::from_utf8_lossy(&deduce.stdout);
    assert!(
        stdout.contains("term: trim(dbl(inc(x)))"),
        "unexpected deduction: {stdout}"
    );
    assert!(stdout.contains("step: inc(x)"));
    assert!(stdout.contains("step: trim(dbl(inc(x)))"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn synth_cli_substitutes_deduced_body_at_call_sites() {
    let dir = temp_dir("synth-substitute");
    let source = dir.join("site.bplus");
    let output = dir.join("rewritten.bplus");
    std::fs::write(
        &source,
        "#[total]\n\
         fn inc(x: i64[0..100]) -> i64[0..101] requires(x >= 0) ensures(result == x + 1) {\n\
         return x + 1\n\
         }\n\
         fn target(x: i64[0..100]) -> i64 { return inc(5) + inc(x) }\n\
         fn main() { print_i64(target(1)) }\n",
    )
    .expect("write source");
    let deduce = bpc()
        .arg("synth")
        .arg("deduce")
        .arg(&source)
        .arg("--goal")
        .arg("result == x + 1")
        .arg("--param")
        .arg("x:i64")
        .arg("--require")
        .arg("x >= 0")
        .arg("--site")
        .arg("inc")
        .arg("-o")
        .arg(&output)
        .output()
        .expect("run synth deduce");
    assert!(
        deduce.status.success(),
        "synth deduce failed: {}",
        String::from_utf8_lossy(&deduce.stderr)
    );
    let rewritten = std::fs::read_to_string(&output).expect("read rewritten source");
    assert!(!rewritten.contains("inc(5)"), "{rewritten}");
    assert!(!rewritten.contains("inc(x)"), "{rewritten}");
    assert!(rewritten.contains("(5 + 1)"), "{rewritten}");
    assert!(rewritten.contains("(x + 1)"), "{rewritten}");
    let check = bpc()
        .arg("strict")
        .arg(&output)
        .output()
        .expect("run strict");
    assert!(
        check.status.success(),
        "rewritten program failed strict: {}",
        String::from_utf8_lossy(&check.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
