use crate::ptx::{PtxOptions, generate, generate_adamw};
use bpc_mir::MirProgram;

fn lower(source: &str) -> MirProgram {
    let parsed = bpc_parser::parse_program(source, "gpu_test.bplus").expect("parse");
    let resolution = bpc_resolver::resolve_program(&parsed, "gpu_test.bplus").expect("resolve");
    let checked =
        bpc_typecheck::check_program(&parsed, &resolution, "gpu_test.bplus").expect("typecheck");
    let hir = bpc_hir::lower_program(&parsed, &resolution, &checked, "gpu_test.bplus")
        .expect("hir");
    let bir = bpc_bir::lower_program(&hir, "gpu_test.bplus").expect("bir");
    let mut mir = bpc_mir::lower_program(&hir, &bir, "gpu_test.bplus").expect("mir");
    bpc_mir::optimize_program_with_granlund(&mut mir);
    mir
}

fn emit(source: &str) -> String {
    let program = lower(source);
    generate(&program, &PtxOptions::default()).expect("ptx")
}

const MATMUL: &str = "#[gpu]\nfn gemm_tiled(a: *f32, b: *f32, c: *f32, n: i64) {\n    c[0] = a[0] * b[0]\n}";

const BITPLANE: &str = "#[gpu]\nfn bitplane_popc(a: *u32, b: *u32, out: *u32, n: i64) {\n    out[0] = a[0] ^ b[0]\n}";

const QUANT: &str = "#[gpu]\nfn quant_dot(a: *i8, b: *i8, out: *i32, n: i64) {\n    out[0] = (a[0] as i32) * (b[0] as i32)\n}";

const FUSION: &str = "#[gpu]\nfn fused_linear_silu_layernorm(a: *f32, b: *f32, c: *f32, d: *f32) {\n    d[0] = a[0] + b[0] + c[0]\n}";

const ADAMW: &str = "#[gpu]\nfn adamw_step(w: *f32, g: *f32, m: *f32, v: *f32, n: i64) {\n    w[0] = w[0] - g[0] * m[0] + v[0]\n}";

#[test]
fn emits_header_and_target() {
    let text = emit(MATMUL);
    assert!(text.starts_with(".version 8.5\n.target sm_120\n.address_size 64\n\n"));
    assert!(text.contains(".visible .entry gemm_tiled("));
}

#[test]
fn emits_tensor_core_tiled_matmul_with_cp_async_double_buffer() {
    let text = emit(MATMUL);
    assert!(text.contains("ldmatrix.sync.aligned.x4.m8n8.shared.b16"));
    assert!(text.contains("ldmatrix.sync.aligned.x4.trans.m8n8.shared.b16"));
    assert!(text.contains("mma.sync.aligned.m16n8k16.row.col.f32.f16.f16.f32"));
    assert!(text.contains("cp.async.ca.shared.global"));
    assert!(text.contains("cp.async.commit_group"));
    assert!(text.contains("cp.async.wait_group 1"));
    assert!(text.contains("cp.async.wait_group 0"));
    assert!(text.contains("bar.sync 0"));
    assert!(text.contains(".shared .align 16 .f32 As[640]"));
    assert!(text.contains("mad.lo.u32 %r_soff, %r_lrow, 20, %r_soff"));
    assert!(text.contains("mad.lo.u32 %r_hoff, %r_row, 24, %r_col"));
}

#[test]
fn emits_bitplane_lop3_and_popc() {
    let text = emit(BITPLANE);
    assert!(text.contains("lop3.b32"));
    assert!(text.contains("popc.b32"));
    assert!(text.contains("ld.global.v4.u32"));
}

#[test]
fn emits_quant_dot_with_dp4a() {
    let text = emit(QUANT);
    assert!(text.contains("dp4a.s32.s32"));
    assert!(text.contains("bar.sync 0"));
}

#[test]
fn emits_mega_fused_linear_bias_activation_and_norm() {
    let text = emit(FUSION);
    assert!(text.contains("fma.rn.f32"));
    assert!(text.contains("ex2.approx.f32"));
    assert!(text.contains("rcp.approx.f32"));
    assert!(text.contains("tanh.approx.f32"));
    assert!(text.contains("rsqrt.approx.f32"));
    assert!(text.contains("bar.sync 0"));
    assert!(text.contains(".shared .align 4 .f32 smem[512]"));
    assert!(text.contains("fused_linear_silu_layernorm"));
}

#[test]
fn emits_adamw_fp16_bf16_and_fp32_accumulators() {
    let source = ADAMW;
    let program = lower(source);
    let text = generate(&program, &PtxOptions::default()).expect("ptx");
    assert!(text.contains("adamw_step"));
    assert!(text.contains("cvt.f32.f16"));
    assert!(text.contains("cvt.rn.f16.f32"));
    assert!(text.contains("cvt.f32.bf16"));
    assert!(text.contains("cvt.rn.bf16.f32"));
    assert!(text.contains("fma.rn.f32"));
    assert!(text.contains("mul.f32"));
    assert!(text.contains("sqrt.rn.f32"));
    let function = program
        .functions
        .iter()
        .find(|function| function.name == "adamw_step")
        .expect("adamw function");
    let public = generate_adamw(function).expect("adamw");
    assert!(!public.contains("mma.sync"));
    assert_eq!(public, text);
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
