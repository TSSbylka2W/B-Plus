use crate::hybrid_host::{
    BuiltinIds, find_builtin, generate_ptx, next_function_id, rewrite_host, target_sm,
};
use crate::hybrid_kernel;
use crate::hybrid_shape::loop_shape;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirProgram, ScopePolicy, TargetDevice, find_loops};

struct Candidate {
    index: usize,
    header: usize,
    nodes: Vec<usize>,
    preheader: Option<usize>,
    percent: u8,
}

fn collect_candidates(program: &MirProgram, scope: &ScopePolicy) -> Vec<Candidate> {
    let mut targets = Vec::new();
    for (index, function) in program.functions.iter().enumerate() {
        let name = function.name.clone();
        for item in find_loops(function) {
            let TargetDevice::HybridSplit { gpu_percent } = scope.loop_device(&name, item.header)
            else {
                continue;
            };
            if gpu_percent == 0 {
                continue;
            }
            targets.push(Candidate {
                index,
                header: item.header,
                nodes: item.nodes.clone(),
                preheader: item.preheader,
                percent: gpu_percent.clamp(1, 100),
            });
        }
    }
    targets
}

fn resolve_ids(program: &MirProgram) -> (BuiltinIds, usize) {
    let mut next = next_function_id(program);
    let allocate = |kind: BuiltinFunction, next: &mut usize| -> FunctionId {
        if let Some(id) = find_builtin(program, kind) {
            return id;
        }
        let id = FunctionId::new(*next);
        *next = next.saturating_add(1);
        id
    };
    let ids = BuiltinIds {
        start: allocate(BuiltinFunction::HybridStart, &mut next),
        finish: allocate(BuiltinFunction::HybridFinish, &mut next),
        gpu: allocate(BuiltinFunction::GpuGlobalId, &mut next),
    };
    (ids, next)
}

fn register_builtins(program: &mut MirProgram, ids: &BuiltinIds) {
    if find_builtin(program, BuiltinFunction::HybridStart).is_none() {
        program
            .builtins
            .push((ids.start, BuiltinFunction::HybridStart));
    }
    if find_builtin(program, BuiltinFunction::HybridFinish).is_none() {
        program
            .builtins
            .push((ids.finish, BuiltinFunction::HybridFinish));
    }
    if find_builtin(program, BuiltinFunction::GpuGlobalId).is_none() {
        program
            .builtins
            .push((ids.gpu, BuiltinFunction::GpuGlobalId));
    }
}

fn lower_loop(
    function: &mut bpc_mir::MirFunction,
    candidate: &Candidate,
    ids: &BuiltinIds,
    sm: &str,
    next: &mut usize,
    consts: &std::collections::HashMap<bpc_hir::GlobalId, u64>,
) -> Option<bpc_mir::MirFunction> {
    let shape = loop_shape(
        function,
        candidate.header,
        &candidate.nodes,
        candidate.preheader,
    )?;
    let kernel_id = FunctionId::new(*next);
    let info = hybrid_kernel::build_kernel(
        function,
        shape.body,
        shape.iv,
        shape.limit,
        ids.gpu,
        kernel_id,
        consts,
    )?;
    let ptx = generate_ptx(&info, ids.gpu, sm)?;
    *next = (*next).saturating_add(1);
    rewrite_host(function, &shape, candidate.percent, &ptx, &info, ids);
    Some(info.function)
}

pub fn lower_program(program: &mut MirProgram, scope: &ScopePolicy) -> usize {
    let candidates = collect_candidates(program, scope);
    if candidates.is_empty() {
        return 0;
    }
    let Some(sm) = target_sm() else {
        return 0;
    };
    let (ids, mut next) = resolve_ids(program);
    let consts = crate::hybrid_consts::collect(program);
    let mut kernels = Vec::new();
    for candidate in &candidates {
        let Some(function) = program.functions.get_mut(candidate.index) else {
            continue;
        };
        if let Some(kernel) = lower_loop(function, candidate, &ids, &sm, &mut next, &consts) {
            kernels.push(kernel);
        }
    }
    if kernels.is_empty() {
        return 0;
    }
    let lowered = kernels.len();
    register_builtins(program, &ids);
    program.functions.extend(kernels);
    lowered
}
