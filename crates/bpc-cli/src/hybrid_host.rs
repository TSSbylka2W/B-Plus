use crate::hybrid_kernel::{self, KernelInfo};
use crate::hybrid_shape::{LoopShape, i64_ty};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirConst, MirFunction, MirInstr, MirProgram, MirVReg, MirVRegInfo};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

pub struct BuiltinIds {
    pub start: FunctionId,
    pub finish: FunctionId,
    pub gpu: FunctionId,
}

struct HostRegs {
    start_fn: MirVReg,
    ptx_ptr: MirVReg,
    ptx_len: MirVReg,
    const_percent: MirVReg,
    const_100: MirVReg,
    scaled: MirVReg,
    gpu_count: MirVReg,
    handle: MirVReg,
    zero: MirVReg,
    nonneg: MirVReg,
    cpu_begin: MirVReg,
    finish_fn: MirVReg,
    finish_ret: MirVReg,
}

pub fn target_sm() -> Option<String> {
    let cuda = bpc_rt::nvcuda::NvCuda::load().ok()?;
    let device = cuda.first_device().ok()?;
    Some(format!("sm_{}{}", device.major, device.minor))
}

pub fn generate_ptx(info: &KernelInfo, gpu_id: FunctionId, sm: &str) -> Option<String> {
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

fn alloc_regs(function: &mut MirFunction) -> HostRegs {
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
    HostRegs {
        start_fn,
        ptx_ptr,
        ptx_len,
        const_percent,
        const_100,
        scaled,
        gpu_count,
        handle,
        zero,
        nonneg,
        cpu_begin,
        finish_fn,
        finish_ret,
    }
}

fn setup_instrs(
    ptx: &str,
    percent: u8,
    shape: &LoopShape,
    info: &KernelInfo,
    ids: &BuiltinIds,
    regs: &HostRegs,
) -> Vec<MirInstr> {
    let length = u64::try_from(ptx.len()).unwrap_or(0);
    let const_i64 = |dest: MirVReg, value: u64| MirInstr::Const {
        dest,
        value: MirConst::Int(value),
    };
    vec![
        MirInstr::FuncAddr {
            dest: regs.start_fn,
            function: ids.start,
        },
        MirInstr::Const {
            dest: regs.ptx_ptr,
            value: MirConst::String(ptx.to_owned()),
        },
        const_i64(regs.ptx_len, length),
        const_i64(regs.const_percent, u64::from(percent)),
        const_i64(regs.const_100, 100),
        MirInstr::Binary {
            dest: regs.scaled,
            op: BinaryOp::Multiply,
            left: shape.limit,
            right: regs.const_percent,
        },
        MirInstr::Binary {
            dest: regs.gpu_count,
            op: BinaryOp::Divide,
            left: regs.scaled,
            right: regs.const_100,
        },
        MirInstr::Call {
            dest: Some(regs.handle),
            callee: regs.start_fn,
            args: vec![
                regs.ptx_ptr,
                regs.ptx_len,
                info.src_param,
                info.dst_param,
                regs.gpu_count,
            ],
            sret: None,
        },
        const_i64(regs.zero, 0),
        MirInstr::Binary {
            dest: regs.nonneg,
            op: BinaryOp::GreaterEqual,
            left: regs.handle,
            right: regs.zero,
        },
        MirInstr::Select {
            dest: regs.cpu_begin,
            condition: regs.nonneg,
            then_value: regs.gpu_count,
            else_value: regs.zero,
        },
        MirInstr::FuncAddr {
            dest: regs.finish_fn,
            function: ids.finish,
        },
    ]
}

pub fn rewrite_host(
    function: &mut MirFunction,
    shape: &LoopShape,
    percent: u8,
    ptx: &str,
    info: &KernelInfo,
    ids: &BuiltinIds,
) {
    let regs = alloc_regs(function);
    let setup = setup_instrs(ptx, percent, shape, info, ids, &regs);
    let setup_len = setup.len();
    let preheader = &mut function.blocks[shape.preheader];
    preheader
        .instrs
        .splice(shape.init_pos..shape.init_pos, setup);
    preheader.instrs[shape.init_pos + setup_len] = MirInstr::Copy {
        dest: shape.iv,
        source: regs.cpu_begin,
    };
    let finish_call = MirInstr::Call {
        dest: Some(regs.finish_ret),
        callee: regs.finish_fn,
        args: vec![regs.handle, info.dst_param],
        sret: None,
    };
    function.blocks[shape.exit].instrs.insert(0, finish_call);
}

pub fn find_builtin(program: &MirProgram, kind: BuiltinFunction) -> Option<FunctionId> {
    program
        .builtins
        .iter()
        .find_map(|(id, entry)| (*entry == kind).then_some(*id))
}

pub fn next_function_id(program: &MirProgram) -> usize {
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
