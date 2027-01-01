use crate::hybrid_kernel_remap::{
    BodyPlan, HostDefs, RemapBinds, analyze_body, build_body, chain_regs, collect_defs, i64_ty,
    limit_param,
};
use bpc_hir::{FunctionId, GlobalId, NeuroFlags};
use bpc_mir::{
    MirBlock, MirBlockId, MirFunction, MirInstr, MirProgram, MirTerminator, MirVReg, MirVRegInfo,
};
use bpc_parser::ast::BinaryOp;
use bpc_resolver::DefId;
use bpc_typecheck::Ty;
use std::collections::HashMap;

pub const KERNEL_NAME: &str = "bpc_hybrid_kernel";

pub struct KernelInfo {
    pub function: MirFunction,
    pub src_param: MirVReg,
    pub dst_param: MirVReg,
}

fn new_reg(vregs: &mut Vec<MirVRegInfo>, ty: Ty) -> MirVReg {
    let index = vregs.len();
    vregs.push(MirVRegInfo::plain(ty));
    MirVReg::new(index)
}

struct KernelRegs {
    k_src: MirVReg,
    k_dst: MirVReg,
    k_count: MirVReg,
    k_stride: MirVReg,
    gpu_fn: MirVReg,
    gid: MirVReg,
    idx: MirVReg,
    cmp: MirVReg,
    next: MirVReg,
}

fn kernel_regs(vregs: &mut Vec<MirVRegInfo>, plan_src: Ty, plan_dst: Ty) -> KernelRegs {
    let i64_type = i64_ty();
    KernelRegs {
        k_src: new_reg(vregs, plan_src),
        k_dst: new_reg(vregs, plan_dst),
        k_count: new_reg(vregs, i64_type.clone()),
        k_stride: new_reg(vregs, i64_type.clone()),
        gpu_fn: new_reg(
            vregs,
            Ty::Fn {
                params: Vec::new(),
                ret: Box::new(i64_type.clone()),
            },
        ),
        gid: new_reg(vregs, i64_type.clone()),
        idx: new_reg(vregs, i64_type.clone()),
        cmp: new_reg(vregs, Ty::Bool),
        next: new_reg(vregs, i64_type),
    }
}

fn build_blocks(
    regs: &KernelRegs,
    extra: Vec<MirInstr>,
    body_instrs: Vec<MirInstr>,
    gpu_fn_id: FunctionId,
) -> Vec<MirBlock> {
    let mut entry = extra;
    entry.push(MirInstr::FuncAddr {
        dest: regs.gpu_fn,
        function: gpu_fn_id,
    });
    entry.push(MirInstr::Call {
        dest: Some(regs.gid),
        callee: regs.gpu_fn,
        args: Vec::new(),
        sret: None,
    });
    entry.push(MirInstr::Copy {
        dest: regs.idx,
        source: regs.gid,
    });
    vec![
        MirBlock {
            instrs: entry,
            terminator: Some(MirTerminator::Goto(MirBlockId::new(1))),
        },
        MirBlock {
            instrs: vec![MirInstr::Binary {
                dest: regs.cmp,
                op: BinaryOp::Less,
                left: regs.idx,
                right: regs.k_count,
            }],
            terminator: Some(MirTerminator::Branch {
                condition: regs.cmp,
                then_block: MirBlockId::new(2),
                else_block: MirBlockId::new(4),
            }),
        },
        MirBlock {
            instrs: body_instrs,
            terminator: Some(MirTerminator::Goto(MirBlockId::new(3))),
        },
        MirBlock {
            instrs: vec![
                MirInstr::Binary {
                    dest: regs.next,
                    op: BinaryOp::Add,
                    left: regs.idx,
                    right: regs.k_stride,
                },
                MirInstr::Copy {
                    dest: regs.idx,
                    source: regs.next,
                },
            ],
            terminator: Some(MirTerminator::Goto(MirBlockId::new(1))),
        },
        MirBlock {
            instrs: Vec::new(),
            terminator: Some(MirTerminator::Return(None)),
        },
    ]
}

fn binds_for(
    defs: &HostDefs,
    iv: MirVReg,
    idx: MirVReg,
    regs: &KernelRegs,
    plan: &BodyPlan,
    limit_reg: MirVReg,
) -> RemapBinds {
    RemapBinds {
        iv,
        idx,
        src_param: plan.src_param,
        dst_param: plan.dst_param,
        limit_param: limit_reg,
        k_src: regs.k_src,
        k_dst: regs.k_dst,
        k_count: regs.k_count,
        load_index: plan.load_index,
        store_index: plan.store_index,
        load_regs: chain_regs(defs, plan.load_base),
        store_regs: chain_regs(defs, plan.store_base),
    }
}

pub fn build_kernel(
    function: &MirFunction,
    body_index: usize,
    iv: MirVReg,
    limit: MirVReg,
    gpu_fn_id: FunctionId,
    kernel_id: FunctionId,
    consts: &HashMap<GlobalId, u64>,
) -> Option<KernelInfo> {
    let original = &function.blocks.get(body_index)?.instrs;
    let body_instrs = crate::hybrid_consts::fold_body(original, consts)?;
    let mut folded = function.clone();
    folded.blocks[body_index].instrs = body_instrs;
    let defs = collect_defs(&folded, body_index, iv);
    let body_instrs = &folded.blocks[body_index].instrs;
    let plan = analyze_body(&folded, &defs, iv, body_instrs)?;
    let limit_reg = limit_param(&folded, &defs, limit)?;
    let mut vregs = function.vregs.clone();
    let regs = kernel_regs(&mut vregs, plan.src_ty.clone(), plan.dst_ty.clone());
    let binds = binds_for(&defs, iv, regs.idx, &regs, &plan, limit_reg);
    let (extra, rewritten) = build_body(body_instrs, &defs, &binds)?;
    let blocks = build_blocks(&regs, extra, rewritten, gpu_fn_id);
    let params = vec![regs.k_src, regs.k_dst, regs.k_count, regs.k_stride];
    let kernel = MirFunction {
        id: kernel_id,
        def: DefId::new(0),
        name: KERNEL_NAME.to_owned(),
        params,
        param_ranges: vec![None, None, None, None],
        param_min_lengths: vec![None, None, None, None],
        return_range: None,
        total: false,
        secret: false,
        algebra: bpc_hir::AlgebraMode::None,
        neuro_flags: NeuroFlags::NONE.with_gpu(true, false),
        sret: None,
        return_type: Ty::Void,
        vregs,
        slots: Vec::new(),
        blocks,
        entry: MirBlockId::new(0),
    };
    Some(KernelInfo {
        function: kernel,
        src_param: plan.src_param,
        dst_param: plan.dst_param,
    })
}

pub fn kernel_program(kernel: MirFunction, gpu_fn_id: FunctionId) -> MirProgram {
    MirProgram {
        globals: Vec::new(),
        functions: vec![kernel],
        builtins: vec![(gpu_fn_id, bpc_hir::BuiltinFunction::GpuGlobalId)],
    }
}
