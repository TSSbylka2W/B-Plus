use crate::analysis::compute_callees;
use crate::runtime::{builtin_arg_is_ptr, builtin_returns_ptr};
use crate::support::pointer_type;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirInstr, MirProgram, MirTerminator, MirVReg};
use bpc_parser::ast::UnaryOp;
use bpc_typecheck::Ty;
use std::collections::HashMap;

struct ProgramFacts {
    builtins: HashMap<FunctionId, BuiltinFunction>,
    param_ptrs: HashMap<FunctionId, Vec<bool>>,
    return_ptr: HashMap<FunctionId, bool>,
}

impl ProgramFacts {
    fn new(program: &MirProgram) -> Self {
        let builtins = program
            .builtins
            .iter()
            .map(|(id, kind)| (*id, *kind))
            .collect();
        let mut param_ptrs = HashMap::new();
        let mut return_ptr = HashMap::new();
        for function in &program.functions {
            let ptrs = function
                .params
                .iter()
                .map(|param| {
                    function
                        .vregs
                        .get(param.index())
                        .is_some_and(|info| pointer_type(&info.ty))
                })
                .collect();
            param_ptrs.insert(function.id, ptrs);
            return_ptr.insert(function.id, pointer_type(&function.return_type));
        }
        Self {
            builtins,
            param_ptrs,
            return_ptr,
        }
    }
}

struct PtrState<'a> {
    ptr: &'a mut [bool],
    changed: &'a mut bool,
}

struct Ctx<'a> {
    facts: &'a ProgramFacts,
    function: &'a MirFunction,
    callee: &'a [Option<FunctionId>],
}

fn mark(state: &mut PtrState<'_>, reg: MirVReg) {
    if let Some(slot) = state.ptr.get_mut(reg.index())
        && !*slot
    {
        *slot = true;
        *state.changed = true;
    }
}

fn propagate_call(
    ctx: &Ctx<'_>,
    target: Option<FunctionId>,
    dest: Option<MirVReg>,
    call_callee: MirVReg,
    args: &[MirVReg],
    state: &mut PtrState<'_>,
) {
    mark(state, call_callee);
    if let Some(target) = target {
        if let Some(kind) = ctx.facts.builtins.get(&target).copied() {
            for (index, arg) in args.iter().enumerate() {
                if builtin_arg_is_ptr(kind, index) {
                    mark(state, *arg);
                }
            }
            if builtin_returns_ptr(kind)
                && let Some(dest) = dest
            {
                mark(state, dest);
            }
            return;
        }
        if let Some(param_ptrs) = ctx.facts.param_ptrs.get(&target) {
            for (index, arg) in args.iter().enumerate() {
                if param_ptrs.get(index).copied().unwrap_or(false) {
                    mark(state, *arg);
                }
            }
        }
        if ctx.facts.return_ptr.get(&target).copied().unwrap_or(false)
            && let Some(dest) = dest
        {
            mark(state, dest);
        }
        return;
    }
    let ty = ctx
        .function
        .vregs
        .get(call_callee.index())
        .map_or(&Ty::Any, |info| &info.ty);
    if let Ty::Fn { params, ret } = ty {
        for (index, arg) in args.iter().enumerate() {
            if params.get(index).is_some_and(pointer_type) {
                mark(state, *arg);
            }
        }
        if pointer_type(ret)
            && let Some(dest) = dest
        {
            mark(state, dest);
        }
    }
}

fn propagate_instr(ctx: &Ctx<'_>, instr: &MirInstr, state: &mut PtrState<'_>) {
    match instr {
        MirInstr::SlotAddr { dest, .. }
        | MirInstr::GlobalAddr { dest, .. }
        | MirInstr::FuncAddr { dest, .. }
        | MirInstr::Unary {
            dest,
            op: UnaryOp::Reference | UnaryOp::MutableReference,
            ..
        } => mark(state, *dest),
        MirInstr::Const { dest, value } => {
            if is_pointer_const(value) {
                mark(state, *dest);
            }
        }
        MirInstr::Copy { dest, source } => {
            if state.ptr.get(source.index()).copied().unwrap_or(false) {
                mark(state, *dest);
            }
            if state.ptr.get(dest.index()).copied().unwrap_or(false) {
                mark(state, *source);
            }
        }
        MirInstr::Cast { dest, target, .. } => {
            if pointer_type(target) {
                mark(state, *dest);
            }
        }
        MirInstr::Offset { dest, base, .. } | MirInstr::Index { dest, base, .. } => {
            mark(state, *dest);
            mark(state, *base);
        }
        MirInstr::Load { dest, address, ty } => {
            mark(state, *address);
            if pointer_type(ty) {
                mark(state, *dest);
            }
        }
        MirInstr::LoadBe { address, .. }
        | MirInstr::Zero { address, .. }
        | MirInstr::Store { address, .. }
        | MirInstr::StoreBe { address, .. }
        | MirInstr::Prefetch { address, .. } => {
            mark(state, *address);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            mark(state, *dest);
            mark(state, *source);
        }
        MirInstr::Call {
            dest,
            callee: call_callee,
            args,
            sret,
        } => {
            if let Some(sret) = sret {
                mark(state, *sret);
            }
            let target = ctx.callee.get(call_callee.index()).copied().flatten();
            propagate_call(ctx, target, *dest, *call_callee, args, state);
        }
        MirInstr::VectorBinary {
            dest, left, right, ..
        }
        | MirInstr::VectorSimd {
            dest, left, right, ..
        } => {
            mark(state, *dest);
            mark(state, *left);
            mark(state, *right);
        }
        MirInstr::VectorUnary { dest, operand, .. } => {
            mark(state, *dest);
            mark(state, *operand);
        }
        MirInstr::VectorCompare { left, right, .. } => {
            mark(state, *left);
            mark(state, *right);
        }
        MirInstr::ScanEq { source, .. } => mark(state, *source),
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            mark(state, *dest);
            mark(state, *data);
            mark(state, *table);
        }
        MirInstr::Select {
            dest,
            then_value,
            else_value,
            ..
        } => propagate_select(*dest, *then_value, *else_value, state),
        MirInstr::Binary { .. }
        | MirInstr::MulHigh { .. }
        | MirInstr::Unary { .. }
        | MirInstr::BoundsCheck { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
    }
}

fn is_pointer_const(value: &bpc_mir::MirConst) -> bool {
    matches!(
        value,
        bpc_mir::MirConst::String(_)
            | bpc_mir::MirConst::Char(_)
            | bpc_mir::MirConst::Byte(_)
            | bpc_mir::MirConst::ByteString(_)
    )
}

fn propagate_select(
    dest: MirVReg,
    then_value: MirVReg,
    else_value: MirVReg,
    state: &mut PtrState<'_>,
) {
    let then_ptr = state.ptr.get(then_value.index()).copied().unwrap_or(false);
    let else_ptr = state.ptr.get(else_value.index()).copied().unwrap_or(false);
    if then_ptr || else_ptr {
        mark(state, dest);
        mark(state, then_value);
        mark(state, else_value);
    }
}

pub fn infer_pointer_flags(program: &MirProgram, function: &MirFunction) -> Vec<bool> {
    let facts = ProgramFacts::new(program);
    let callee = compute_callees(function);
    let ctx = Ctx {
        facts: &facts,
        function,
        callee: &callee,
    };
    let count = function.vregs.len();
    let mut ptr = vec![false; count];
    for param in &function.params {
        let is_ptr = function
            .vregs
            .get(param.index())
            .is_some_and(|info| pointer_type(&info.ty));
        if is_ptr && let Some(slot) = ptr.get_mut(param.index()) {
            *slot = true;
        }
    }
    if let Some(sret) = function.sret
        && let Some(slot) = ptr.get_mut(sret.index())
    {
        *slot = true;
    }
    for _ in 0..256 {
        let mut changed = false;
        {
            let mut state = PtrState {
                ptr: ptr.as_mut_slice(),
                changed: &mut changed,
            };
            for block in &function.blocks {
                for instr in &block.instrs {
                    propagate_instr(&ctx, instr, &mut state);
                }
                if let Some(MirTerminator::Return(Some(value))) = &block.terminator
                    && pointer_type(&function.return_type)
                {
                    mark(&mut state, *value);
                }
            }
        }
        if !changed {
            break;
        }
    }
    ptr
}
