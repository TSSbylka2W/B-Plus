use super::{MirFunction, HashMap, FunctionId, BuiltinFunction, verify_after_pass, instr_count, MAX_HEAVY_INSTRS, optimize_function_core, optimize_function_before_polyhedral, profile_pass, MirInstr, MirVReg};
pub fn vectorize_and_split(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    let mut changed = crate::opt_vectorize::vectorize_loops(function, builtins);
    verify_after_pass(function, "vectorize");
    let model = crate::opt_hw_model::HwModel::detect();
    if crate::opt_multiversion::split_loops_with_builtins(function, &model, builtins) {
        changed = true;
        verify_after_pass(function, "split_loops");
    }
    changed
}

#[cfg(debug_assertions)]
fn tv_snapshot(function: &MirFunction) -> Option<MirFunction> {
    let instrs: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    let small = function.sret.is_none()
        && function.params.len() <= 2
        && function.blocks.len() <= 64
        && instrs <= 512;
    small.then(|| function.clone())
}

#[cfg(debug_assertions)]
fn tv_check(
    before: Option<MirFunction>,
    after: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) {
    let Some(before) = before else {
        return;
    };
    let entries: Vec<(FunctionId, BuiltinFunction)> =
        builtins.iter().map(|(id, kind)| (*id, *kind)).collect();
    let old = crate::ir::MirProgram {
        globals: Vec::new(),
        functions: vec![before],
        builtins: entries.clone(),
    };
    let new = crate::ir::MirProgram {
        globals: Vec::new(),
        functions: vec![after.clone()],
        builtins: entries,
    };
    let report = crate::validate_translation(&old, &new);
    debug_assert!(
        report.passed(),
        "translation validation rejected `{}`: {:?}",
        after.name,
        report
    );
}

#[cfg(not(debug_assertions))]
fn tv_snapshot(_: &MirFunction) -> Option<MirFunction> {
    None
}

#[cfg(not(debug_assertions))]
fn tv_check(
    _: Option<MirFunction>,
    _: &MirFunction,
    _: &HashMap<FunctionId, BuiltinFunction>,
) {
}

pub fn optimize_function(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    vectorize: bool,
    full_granlund: bool,
) {
    let fn_start = std::time::Instant::now();
    let snapshot = tv_snapshot(function);
    let heavy = instr_count(function) > MAX_HEAVY_INSTRS;
    let phase_order = crate::opt_options::current_options().phase_order;
    if phase_order == crate::opt_options::PhaseOrder::BitPackFirst {
        crate::opt_memory_pack::optimize_memory_pack(function, builtins);
        verify_after_pass(function, "optimize_memory_pack_first");
    }
    if phase_order == crate::opt_options::PhaseOrder::PolyhedralFirst {
        crate::opt_polyhedral::optimize_polyhedral(function);
        verify_after_pass(function, "optimize_polyhedral_first");
    }
    if full_granlund {
        optimize_function_core(function, true, true);
    } else {
        optimize_function_before_polyhedral(function);
    }
    if heavy {
        tv_check(snapshot, function, builtins);
        return;
    }
    crate::opt_tropical::reduce_tropical(function, builtins);
    verify_after_pass(function, "reduce_tropical");
    if phase_order != crate::opt_options::PhaseOrder::PolyhedralFirst {
        let start = std::time::Instant::now();
        crate::opt_polyhedral::optimize_polyhedral(function);
        profile_pass("polyhedral", start);
    }
    verify_after_pass(function, "optimize_polyhedral");
    if vectorize {
        let model = crate::opt_roofline::RooflineModel::detect();
        for report in crate::opt_roofline::analyze_roofline(function, &model) {
            crate::opt_telemetry::record_roofline(report);
        }
        let start = std::time::Instant::now();
        vectorize_and_split(function, builtins);
        profile_pass("vectorize", start);
    }
    let start = std::time::Instant::now();
    optimize_function_tail(function, builtins);
    profile_pass("tail_total", start);
    profile_pass("fn_total", fn_start);
    tv_check(snapshot, function, builtins);
}

pub fn optimize_function_tail(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) {
    if crate::opt_options::current_options().force_unroll() {
        crate::opt_unroll::unroll_reductions(function);
        verify_after_pass(function, "unroll_reductions");
    }
    if crate::opt_options::current_options().speculate_branches() {
        crate::opt_speculate::speculate_branches(function);
        verify_after_pass(function, "speculate_branches");
    }
    if crate::opt_options::current_options().pack_scalars() {
        crate::opt_pack_scalars::pack_scalar_stores(function);
        verify_after_pass(function, "pack_scalars");
    }
    if crate::opt_options::current_options().phase_order
        != crate::opt_options::PhaseOrder::BitPackFirst
    {
        crate::opt_memory_pack::optimize_memory_pack(function, builtins);
        verify_after_pass(function, "optimize_memory_pack");
    }
    crate::opt_buffer_coloring::color_buffers(function, builtins);
    verify_after_pass(function, "color_buffers");
    crate::opt_soa_narrowing::narrow_slots(function);
    verify_after_pass(function, "narrow_slots");
    crate::opt_match_vectorize::vectorize_matches(function, builtins);
    verify_after_pass(function, "vectorize_matches");
    crate::opt_soa_layout::optimize_soa_layout(function);
    verify_after_pass(function, "optimize_soa_layout");
    crate::opt_morton::apply_morton(function);
    verify_after_pass(function, "apply_morton");
    crate::opt_cfg::eliminate_dead_code(function);
    verify_after_pass(function, "morton_dce");
    crate::opt_algebra_simd::lower_vector_simd(function);
    verify_after_pass(function, "lower_vector_simd");
}

pub fn defined_vreg(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::MulHigh { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::Offset { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. }
        | MirInstr::LoadBe { dest, .. }
        | MirInstr::Opaque { dest, .. }
        | MirInstr::ReadEvent { dest, .. }
        | MirInstr::Select { dest, .. }
        | MirInstr::VectorCompare { dest, .. }
        | MirInstr::ScanEq { dest, .. } => Some(*dest),
        MirInstr::Call { dest, .. } => *dest,
        MirInstr::Store { .. }
        | MirInstr::StoreBe { .. }
        | MirInstr::MemCopy { .. }
        | MirInstr::VectorBinary { .. }
        | MirInstr::VectorUnary { .. }
        | MirInstr::VectorSimd { .. }
        | MirInstr::ShuffleLut { .. }
        | MirInstr::Zero { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Prefetch { .. } => None,
    }
}
