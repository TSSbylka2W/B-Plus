use crate::hybrid_kernel::{self, KernelInfo};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{
    MirBlockId, MirConst, MirFunction, MirInstr, MirProgram, MirTerminator, MirVReg, MirVRegInfo,
    ScopePolicy, TargetDevice, find_loops,
};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

struct BuiltinIds {
    start: FunctionId,
    finish: FunctionId,
    gpu: FunctionId,
}

struct LoopShape {
    preheader: usize,
    body: usize,
    exit: usize,
    iv: MirVReg,
    limit: MirVReg,
    init_pos: usize,
}

fn i64_ty() -> Ty {
    Ty::Int(IntKind::I64)
}

fn dest_of(instr: &MirInstr) -> Option<MirVReg> {
    match instr {
        MirInstr::Const { dest, .. }
        | MirInstr::Copy { dest, .. }
        | MirInstr::Binary { dest, .. }
        | MirInstr::Unary { dest, .. }
        | MirInstr::Cast { dest, .. }
        | MirInstr::Select { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::Load { dest, .. } => Some(*dest),
        _ => None,
    }
}

fn entry_count(function: &MirFunction, target: usize) -> usize {
    let mut count = 0;
    for block in &function.blocks {
        match &block.terminator {
            Some(MirTerminator::Goto(next)) => {
                if next.index() == target {
                    count += 1;
                }
            }
            Some(MirTerminator::Branch {
                then_block,
                else_block,
                ..
            }) => {
                if then_block.index() == target {
                    count += 1;
                }
                if else_block.index() == target {
                    count += 1;
                }
            }
            _ => {}
        }
    }
    count
}

fn loop_shape(
    function: &MirFunction,
    header: usize,
    nodes: &[usize],
    preheader: Option<usize>,
) -> Option<LoopShape> {
    if nodes.len() != 3 || !nodes.contains(&header) {
        return None;
    }
    let header_block = function.blocks.get(header)?;
    let Some(MirTerminator::Branch {
        condition,
        then_block,
        else_block,
    }) = &header_block.terminator
    else {
        return None;
    };
    let (iv, limit) = header_block.instrs.iter().find_map(|instr| match instr {
        MirInstr::Binary {
            dest,
            op: BinaryOp::Less,
            left,
            right,
        } if dest == condition => Some((*left, *right)),
        _ => None,
    })?;
    let body = then_block.index();
    let exit = else_block.index();
    if !nodes.contains(&body) || nodes.contains(&exit) || entry_count(function, exit) != 1 {
        return None;
    }
    let inc = *nodes.iter().find(|index| **index != header && **index != body)?;
    if function.blocks.get(body)?.terminator != Some(MirTerminator::Goto(MirBlockId::new(inc)))
        || function.blocks.get(inc)?.terminator
            != Some(MirTerminator::Goto(MirBlockId::new(header)))
    {
        return None;
    }
    let preheader = preheader?;
    if function.blocks.get(preheader)?.terminator
        != Some(MirTerminator::Goto(MirBlockId::new(header)))
    {
        return None;
    }
    if function.vregs.get(iv.index())?.ty != i64_ty()
        || function.vregs.get(limit.index())?.ty != i64_ty()
    {
        return None;
    }
    let intrinsics = &function.blocks[preheader].instrs;
    let init_pos = intrinsics
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, instr)| (dest_of(instr) == Some(iv)).then_some(index))?;
    if !matches!(
        intrinsics.get(init_pos)?,
        MirInstr::Const { .. } | MirInstr::Copy { .. }
    ) {
        return None;
    }
    let limit_ready = function.params.contains(&limit)
        || intrinsics[..init_pos]
            .iter()
            .any(|instr| dest_of(instr) == Some(limit));
    if !limit_ready {
        return None;
    }
    Some(LoopShape {
        preheader,
        body,
        exit,
        iv,
        limit,
        init_pos,
    })
}

fn target_sm() -> Option<String> {
    let cuda = bpc_rt::nvcuda::NvCuda::load().ok()?;
    let device = cuda.first_device().ok()?;
    Some(format!("sm_{}{}", device.major, device.minor))
}

fn generate_ptx(info: &KernelInfo, gpu_id: FunctionId, sm: &str) -> Option<String> {
    let options = bpc_backend::ptx::PtxOptions::with_sm(sm).ok()?;
    let program = hybrid_kernel::kernel_program(info.function.clone(), gpu_id);
    let text = bpc_backend::ptx::generate(&program, &options).ok()?;
    (!text.is_empty()).then_some(text)
}

fn add_reg(function: &mut MirFunction, ty: Ty) -> MirVReg {
    let index = function.vregs.len();
    function.vregs.push(MirVRegInfo::plain(ty));
    MirVReg::new(index)
}

fn rewrite_host(
    function: &mut MirFunction,
    shape: &LoopShape,
    percent: u8,
    ptx: &str,
    info: &KernelInfo,
    ids: &BuiltinIds,
) {
    let i64_type = i64_ty();
    let ptr_type = Ty::Ptr(Box::new(i64_type.clone()));
    let start_ty = Ty::Fn {
        params: vec![
            Ty::String,
            i64_type.clone(),
            ptr_type.clone(),
            ptr_type.clone(),
            i64_type.clone(),
        ],
        ret: Box::new(i64_type.clone()),
    };
    let finish_ty = Ty::Fn {
        params: vec![i64_type.clone(), ptr_type],
        ret: Box::new(i64_type.clone()),
    };
    let start_fn = add_reg(function, start_ty);
    let ptx_ptr = add_reg(function, Ty::String);
    let ptx_len = add_reg(function, i64_type.clone());
    let const_percent = add_reg(function, i64_type.clone());
    let const_100 = add_reg(function, i64_type.clone());
    let scaled = add_reg(function, i64_type.clone());
    let gpu_count = add_reg(function, i64_type.clone());
    let handle = add_reg(function, i64_type.clone());
    let zero = add_reg(function, i64_type.clone());
    let nonneg = add_reg(function, Ty::Bool);
    let cpu_begin = add_reg(function, i64_type.clone());
    let finish_fn = add_reg(function, finish_ty);
    let finish_ret = add_reg(function, i64_type);
    let length = u64::try_from(ptx.len()).unwrap_or(0);
    let setup = vec![
        MirInstr::FuncAddr {
            dest: start_fn,
            function: ids.start,
        },
        MirInstr::Const {
            dest: ptx_ptr,
            value: MirConst::String(ptx.to_owned()),
        },
        MirInstr::Const {
            dest: ptx_len,
            value: MirConst::Int(length),
        },
        MirInstr::Const {
            dest: const_percent,
            value: MirConst::Int(u64::from(percent)),
        },
        MirInstr::Const {
            dest: const_100,
            value: MirConst::Int(100),
        },
        MirInstr::Binary {
            dest: scaled,
            op: BinaryOp::Multiply,
            left: shape.limit,
            right: const_percent,
        },
        MirInstr::Binary {
            dest: gpu_count,
            op: BinaryOp::Divide,
            left: scaled,
            right: const_100,
        },
        MirInstr::Call {
            dest: Some(handle),
            callee: start_fn,
            args: vec![
                ptx_ptr,
                ptx_len,
                info.src_param,
                info.dst_param,
                gpu_count,
            ],
            sret: None,
        },
        MirInstr::Const {
            dest: zero,
            value: MirConst::Int(0),
        },
        MirInstr::Binary {
            dest: nonneg,
            op: BinaryOp::GreaterEqual,
            left: handle,
            right: zero,
        },
        MirInstr::Select {
            dest: cpu_begin,
            condition: nonneg,
            then_value: gpu_count,
            else_value: zero,
        },
        MirInstr::FuncAddr {
            dest: finish_fn,
            function: ids.finish,
        },
    ];
    let setup_len = setup.len();
    let preheader = &mut function.blocks[shape.preheader];
    preheader
        .instrs
        .splice(shape.init_pos..shape.init_pos, setup);
    preheader.instrs[shape.init_pos + setup_len] = MirInstr::Copy {
        dest: shape.iv,
        source: cpu_begin,
    };
    let finish_call = MirInstr::Call {
        dest: Some(finish_ret),
        callee: finish_fn,
        args: vec![handle, info.dst_param],
        sret: None,
    };
    function.blocks[shape.exit]
        .instrs
        .insert(0, finish_call);
}

fn find_builtin(program: &MirProgram, kind: BuiltinFunction) -> Option<FunctionId> {
    program
        .builtins
        .iter()
        .find_map(|(id, entry)| (*entry == kind).then_some(*id))
}

fn next_function_id(program: &MirProgram) -> usize {
    let max_function = program
        .functions
        .iter()
        .map(|function| function.id.index())
        .max()
        .unwrap_or(0);
    let max_builtin = program
        .builtins
        .iter()
        .map(|(id, _)| id.index())
        .max()
        .unwrap_or(0);
    max_function.max(max_builtin).saturating_add(1)
}

pub fn lower_program(program: &mut MirProgram, scope: &ScopePolicy) -> usize {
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
    let debug = std::env::var("BPC_HYBRID_DEBUG").is_ok();
    let Some(sm) = target_sm() else {
        if debug {
            eprintln!("hybrid: no sm");
        }
        return 0;
    };
    let mut kernels = Vec::new();
    let mut lowered = 0;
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
            if debug {
                eprintln!(
                    "hybrid: candidate {} header={} nodes={} pre={:?} pct={gpu_percent}",
                    name,
                    item.header,
                    item.nodes.len(),
                    item.preheader
                );
            }
            targets.push((
                index,
                item.header,
                item.nodes.clone(),
                item.preheader,
                gpu_percent.clamp(1, 100),
            ));
        }
    }
    for (index, header, nodes, preheader, percent) in targets {
        let Some(function) = program.functions.get_mut(index) else {
            continue;
        };
        let Some(shape) = loop_shape(function, header, &nodes, preheader) else {
            if debug {
                eprintln!("hybrid: shape reject {header}");
            }
            continue;
        };
        let kernel_id = FunctionId::new(next);
        let Some(info) = hybrid_kernel::build_kernel(
            function,
            shape.body,
            shape.iv,
            shape.limit,
            ids.gpu,
            kernel_id,
        ) else {
            if debug {
                eprintln!("hybrid: kernel reject {header}");
            }
            continue;
        };
        let Some(ptx) = generate_ptx(&info, ids.gpu, &sm) else {
            if debug {
                eprintln!("hybrid: ptx reject {header}");
            }
            continue;
        };
        next = next.saturating_add(1);
        rewrite_host(function, &shape, percent, &ptx, &info, &ids);
        kernels.push(info.function);
        lowered += 1;
    }
    if lowered == 0 {
        return 0;
    }
    if find_builtin(program, BuiltinFunction::HybridStart).is_none() {
        program.builtins.push((ids.start, BuiltinFunction::HybridStart));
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
    program.functions.extend(kernels);
    lowered
}
