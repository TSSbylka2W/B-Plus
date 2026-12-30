use bpc_mir::MirProgram;

fn lower(source: &str) -> MirProgram {
    let parsed = bpc_parser::parse_program(source, "warp_simd.bplus").expect("parse");
    let resolution = bpc_resolver::resolve_program(&parsed, "warp_simd.bplus").expect("resolve");
    let checked =
        bpc_typecheck::check_program(&parsed, &resolution, "warp_simd.bplus").expect("typecheck");
    let hir =
        bpc_hir::lower_program(&parsed, &resolution, &checked, "warp_simd.bplus").expect("hir");
    let bir = bpc_bir::lower_program(&hir, "warp_simd.bplus").expect("bir");
    let mut mir = bpc_mir::lower_program(&hir, &bir, "warp_simd.bplus").expect("mir");
    bpc_mir::optimize_program_with_granlund(&mut mir);
    mir
}

fn batch_source() -> &'static str {
    r"
fn work(index: i64, shared: i64, scratch: i64) -> i64 {
    return index + shared + scratch
}

#[gpu]
fn warp_batch(item_count: i64, output_buffer: *i64) {
    output_buffer[0] = parallel_batch(count: item_count, workers: 4, shared: 10, scratch_bytes: 64, step: work)
}
"
}

fn simd_source() -> &'static str {
    r"
#[gpu]
fn warp_simd(input_left: *i32, input_right: *i32, output_buffer: *i32) {
    var index: i64 = 0
    var va: [32]i32 = [0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]
    var vb: [32]i32 = [0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]
    while index < 32 {
        va[index] = input_left[index]
        vb[index] = input_right[index]
        index = index + 1
    }
    let vec_left: Simd<i32, 32> = va as Simd<i32, 32>
    let vec_right: Simd<i32, 32> = vb as Simd<i32, 32>
    let vec_max: Simd<i32, 32> = simd_max(vec_left, vec_right)
    let vec_eq: Simd<i32, 32> = simd_cmpeq(vec_max, vec_left)
    output_buffer[0] = simd_reduce_max(vec_max) + (simd_movemask(vec_eq) as i32)
}
"
}

#[test]
fn ptx_emits_warp_instructions_for_batch_and_simd() {
    for source in [batch_source(), simd_source()] {
        let program = lower(source);
        let text = bpc_backend::ptx::generate(&program, &bpc_backend::ptx::PtxOptions::default())
            .expect("ptx");
        assert!(text.contains("shfl.sync"));
        assert!(text.contains("vote.ballot"));
        assert!(text.contains("%laneid"));
    }
}

#[test]
fn spirv_emits_subgroup_instructions_for_batch_and_simd() {
    for source in [batch_source(), simd_source()] {
        let program = lower(source);
        let words =
            bpc_backend::spirv::generate(&program, &bpc_backend::spirv::SpirvOptions::default())
                .expect("spirv");
        bpc_backend::spirv::validate_words(&words).expect("valid spirv");
        assert!(words.iter().any(|word| word & 0xFFFF == 339));
        assert!(words.iter().any(|word| word & 0xFFFF == 348));
    }
}
