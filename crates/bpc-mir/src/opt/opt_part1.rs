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

pub fn optimize_function(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    vectorize: bool,
    full_granlund: bool,
) {
    let fn_start = std::time::Instant::now();
    let heavy = instr_count(function) > MAX_HEAVY_INSTRS;
    if full_granlund {
        optimize_function_core(function, true, true);
    } else {
        optimize_function_before_polyhedral(function);
    }
    if heavy {
        return;
    }
    crate::opt_tropical::reduce_tropical(function, builtins);
    verify_after_pass(function, "reduce_tropical");
    let start = std::time::Instant::now();
    crate::opt_polyhedral::optimize_polyhedral(function);
    profile_pass("polyhedral", start);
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
}

pub fn optimize_function_tail(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) {
    crate::opt_memory_pack::optimize_memory_pack(function, builtins);
    verify_after_pass(function, "optimize_memory_pack");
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
