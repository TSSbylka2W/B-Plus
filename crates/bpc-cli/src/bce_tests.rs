use crate::pipeline;

const SOURCE: &str = "fn lookup(xs: [4]i64, idx: i64[0..4]) -> i64 {\n\
    return xs[idx]\n\
}\n\
fn main() {\n\
    let xs: [4]i64 = [1, 2, 3, 4];\n\
    let idx: i64[0..4] = 2;\n\
    print_i64(lookup(xs, idx));\n\
}\n";

fn bir_index_counts(bir: &bpc_bir::BirProgram) -> (usize, usize) {
    let mut proven = 0_usize;
    let mut total = 0_usize;
    for function in &bir.functions {
        for block in &function.blocks {
            for instr in &block.instrs {
                let (bpc_bir::BirInstr::Load { place, .. }
                | bpc_bir::BirInstr::AddressOf { place, .. }
                | bpc_bir::BirInstr::Slice { place, .. }
                | bpc_bir::BirInstr::Store { place, .. }) = instr
                else {
                    continue;
                };
                for projection in &place.path {
                    if let bpc_bir::Projection::Index { proven: flag, .. } = projection {
                        total += 1;
                        if *flag {
                            proven += 1;
                        }
                    }
                }
            }
        }
    }
    (proven, total)
}

fn mir_bounds_checks(mir: &bpc_mir::MirProgram) -> usize {
    mir.functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.instrs)
        .filter(|instr| matches!(instr, bpc_mir::MirInstr::BoundsCheck { .. }))
        .count()
}

#[test]
fn strict_proof_removes_mir_bounds_check() {
    let (program, resolution, checked, analysis) =
        pipeline::frontend_with_analysis(SOURCE, "test.bplus").expect("frontend");
    let hir = bpc_hir::lower_program_with_proven_indices(
        &program,
        &resolution,
        &checked,
        "test.bplus",
        analysis.proven_indices(),
    )
    .expect("hir");
    let bir = bpc_bir::lower_program(&hir, "test.bplus").expect("bir");
    let (proven, total) = bir_index_counts(&bir);
    assert_eq!(
        (proven, total),
        (1, 1),
        "expected one proven index projection"
    );
    let mir = bpc_mir::lower_program(&hir, &bir, "test.bplus").expect("mir");
    assert_eq!(
        mir_bounds_checks(&mir),
        0,
        "proven index kept a bounds check"
    );
}

#[test]
fn without_proof_mir_keeps_bounds_check() {
    let (program, resolution, checked) =
        pipeline::frontend(SOURCE, "test.bplus").expect("frontend");
    let hir = bpc_hir::lower_program(&program, &resolution, &checked, "test.bplus").expect("hir");
    let bir = bpc_bir::lower_program(&hir, "test.bplus").expect("bir");
    let (proven, total) = bir_index_counts(&bir);
    assert_eq!((proven, total), (0, 1));
    let mir = bpc_mir::lower_program(&hir, &bir, "test.bplus").expect("mir");
    assert_eq!(
        mir_bounds_checks(&mir),
        1,
        "unproven index lost its bounds check"
    );
}

const ARITH_SOURCE: &str = "struct Buf<const N: i64> { data: [N + 1]i64 }\n\
fn get<const N: i64>(buf: Buf<N>, idx: i64[0..N - 1]) -> i64 { return buf.data[idx] }\n\
fn main() { let b: Buf<4> = Buf::<4> { data: [1, 2, 3, 4, 5] }; print_i64(get::<4>(b, 2)) }\n";

#[test]
fn const_arithmetic_proof_removes_mir_bounds_check() {
    let (program, resolution, checked, analysis) =
        pipeline::frontend_with_analysis(ARITH_SOURCE, "test.bplus").expect("frontend");
    let hir = bpc_hir::lower_program_with_proven_indices(
        &program,
        &resolution,
        &checked,
        "test.bplus",
        analysis.proven_indices(),
    )
    .expect("hir");
    let bir = bpc_bir::lower_program(&hir, "test.bplus").expect("bir");
    let (proven, total) = bir_index_counts(&bir);
    assert_eq!((proven, total), (1, 1));
    let mir = bpc_mir::lower_program(&hir, &bir, "test.bplus").expect("mir");
    assert_eq!(mir_bounds_checks(&mir), 0);
}
