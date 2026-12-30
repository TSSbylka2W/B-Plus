use crate::ptx::{PtxOptions, generate};
use bpc_mir::MirProgram;

fn lower(source: &str) -> MirProgram {
    let parsed = bpc_parser::parse_program(source, "gpu_test.bplus").expect("parse");
    let resolution = bpc_resolver::resolve_program(&parsed, "gpu_test.bplus").expect("resolve");
    let checked =
        bpc_typecheck::check_program(&parsed, &resolution, "gpu_test.bplus").expect("typecheck");
    let hir =
        bpc_hir::lower_program(&parsed, &resolution, &checked, "gpu_test.bplus").expect("hir");
    let bir = bpc_bir::lower_program(&hir, "gpu_test.bplus").expect("bir");
    let mut mir = bpc_mir::lower_program(&hir, &bir, "gpu_test.bplus").expect("mir");
    bpc_mir::optimize_program_with_granlund(&mut mir);
    mir
}

fn emit(source: &str) -> String {
    let program = lower(source);
    generate(&program, &PtxOptions::default()).expect("ptx")
}

const MATMUL: &str =
    "#[gpu]\nfn gemm_tiled(a: *f32, b: *f32, c: *f32, n: i64) {\n    c[0] = a[0] * b[0]\n}";

const BITPLANE: &str =
    "#[gpu]\nfn bitplane_popc(a: *u32, b: *u32, out: *u32, n: i64) {\n    out[0] = a[0] ^ b[0]\n}";

const QUANT: &str = "#[gpu]\nfn quant_dot(a: *i8, b: *i8, out: *i64, n: i64) {\n    let left: i64 = a[0] as i64\n    let right: i64 = b[0] as i64\n    out[0] = gpu_dp4a(left, right, n)\n}";

const FUSION: &str = "#[gpu]\nfn linear_activation(a: *f32, out: *f32, n: i64) {\n    let value: f32 = a[0]\n    let activated: f32 = gpu_tanh(gpu_exp2(value))\n    let scaled: f32 = gpu_rcp(gpu_rsqrt(activated))\n    let fused: f32 = gpu_fma(scaled, a[1], value)\n    gpu_barrier()\n    out[0] = fused\n}";

const ADAMW: &str = "#[gpu]\nfn adamw_step(w: *f32, g: *f32, m: *f32, v: *f32, n: i64) {\n    w[0] = w[0] - g[0] * m[0] + v[0]\n}";

const POPC: &str = "#[gpu]\nfn count_bits(a: *i64, out: *i64) {\n    out[0] = gpu_popc(a[0])\n}";

#[test]
fn emits_header_and_target() {
    let text = emit(MATMUL);
    assert!(text.starts_with(".version 8.8\n.target sm_120\n.address_size 64\n\n"));
    assert!(text.contains(".visible .entry gemm_tiled("));
    assert!(text.contains("mul.f32"));
    assert!(text.contains("st.global.f32"));
    assert!(!text.contains("mma.sync"));
    assert!(!text.contains("ldmatrix"));
    assert!(!text.contains("cp.async"));
}

#[test]
fn emits_universal_scalar_and_vector_pipeline() {
    let text = emit(BITPLANE);
    assert!(text.contains("lop3.b32"));
    assert!(text.contains("ld.global.u32"));
    let popc = emit(POPC);
    assert!(popc.contains("popc.b32"));
    assert!(popc.contains("shr.u64"));
}

#[test]
fn emits_quant_dot_with_dp4a_from_builtin() {
    let text = emit(QUANT);
    assert!(text.contains("dp4a.s32.s32"));
    assert!(text.contains("cvt.u32.u64"));
}

#[test]
fn emits_math_intrinsics_and_barrier() {
    let text = emit(FUSION);
    assert!(text.contains("fma.rn.f32"));
    assert!(text.contains("ex2.approx.f32"));
    assert!(text.contains("rcp.approx.f32"));
    assert!(text.contains("tanh.approx.f32"));
    assert!(text.contains("rsqrt.approx.f32"));
    assert!(text.contains("bar.sync 0"));
    assert!(text.contains("linear_activation"));
}

#[test]
fn emits_fp32_arithmetic_for_adamw_kernel() {
    let text = emit(ADAMW);
    assert!(text.contains("adamw_step"));
    assert!(text.contains("fma.rn.f32"));
    assert!(text.contains("add.f32"));
    assert!(!text.contains("mul.f32"));
    assert!(!text.contains("sub.f32"));
    assert!(!text.contains("mma.sync"));
}

#[test]
fn rejects_program_without_gpu_kernels() {
    let program = lower("fn helper(x: i64) -> i64 { return x + 1 }");
    assert!(generate(&program, &PtxOptions::default()).is_err());
}

#[test]
fn rejects_invalid_sm_option() {
    assert!(PtxOptions::with_sm("bad").is_err());
    assert!(PtxOptions::with_sm("sm_90").is_ok());
}
