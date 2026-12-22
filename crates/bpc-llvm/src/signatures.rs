use crate::context::FuncSig;
use crate::support::{DOUBLE, I64, PTR, VOID, pointer_type, range_attribute};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirInstr, MirProgram, MirTerminator, MirVReg};
use bpc_typecheck::Ty;
use std::collections::HashMap;
pub fn address_taken_builtins(
    program: &MirProgram,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Vec<BuiltinFunction> {
    let mut taken = Vec::new();
    for function in &program.functions {
        let mut addrs: Vec<(MirVReg, BuiltinFunction)> = Vec::new();
        for block in &function.blocks {
            for instr in &block.instrs {
                if let MirInstr::FuncAddr { dest, function } = instr
                    && let Some(kind) = builtins.get(function)
                {
                    addrs.push((*dest, *kind));
                }
            }
        }
        for (reg, kind) in addrs {
            let escapes = function.blocks.iter().any(|block| {
                block.instrs.iter().any(|instr| escapes_use(instr, reg))
                    || block
                        .terminator
                        .as_ref()
                        .is_some_and(|term| term_mentions(term, reg))
            });
            if escapes && !taken.contains(&kind) {
                taken.push(kind);
            }
        }
    }
    taken
}
fn escapes_use(instr: &MirInstr, reg: MirVReg) -> bool {
    match instr {
        MirInstr::Call {
            callee, args, sret, ..
        } => *callee != reg && (args.contains(&reg) || *sret == Some(reg)),
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. } => false,
        other => instr_hits(other, reg),
    }
}
fn term_mentions(term: &MirTerminator, reg: MirVReg) -> bool {
    match term {
        MirTerminator::Branch { condition, .. } => *condition == reg,
        MirTerminator::Return(Some(value)) => *value == reg,
        MirTerminator::Goto(_) | MirTerminator::Return(None) | MirTerminator::Unreachable => false,
    }
}
fn instr_hits(instr: &MirInstr, reg: MirVReg) -> bool {
    let mut hits = false;
    let mut check = |value: &MirVReg| hits |= *value == reg;
    match instr {
        MirInstr::Copy { source, .. }
        | MirInstr::Unary {
            operand: source, ..
        }
        | MirInstr::Cast {
            operand: source, ..
        } => check(source),
        MirInstr::Binary { left, right, .. }
        | MirInstr::VectorBinary { left, right, .. }
        | MirInstr::VectorCompare { left, right, .. }
        | MirInstr::Index {
            base: left,
            index: right,
            ..
        } => {
            check(left);
            check(right);
        }
        MirInstr::VectorUnary { operand, .. } => check(operand),
        MirInstr::ScanEq { source, byte, .. } => {
            check(source);
            check(byte);
        }
        MirInstr::ShuffleLut {
            dest, data, table, ..
        } => {
            check(dest);
            check(data);
            check(table);
        }
        MirInstr::Offset { base, .. }
        | MirInstr::Load { address: base, .. }
        | MirInstr::LoadBe { address: base, .. }
        | MirInstr::Zero { address: base, .. } => check(base),
        MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
            check(address);
            check(value);
        }
        MirInstr::MemCopy { dest, source, .. } => {
            check(dest);
            check(source);
        }
        MirInstr::BoundsCheck { index, length } => {
            check(index);
            check(length);
        }
        MirInstr::Select {
            condition,
            then_value,
            else_value,
            ..
        } => {
            check(condition);
            check(then_value);
            check(else_value);
        }
        MirInstr::Prefetch { address, .. } => check(address),
        MirInstr::Call {
            callee, args, sret, ..
        } => {
            check(callee);
            for arg in args {
                check(arg);
            }
            if let Some(sret) = sret {
                check(sret);
            }
        }
        MirInstr::Const { .. }
        | MirInstr::FuncAddr { .. }
        | MirInstr::SlotAddr { .. }
        | MirInstr::GlobalAddr { .. }
        | MirInstr::Opaque { .. }
        | MirInstr::ReadEvent { .. } => {}
    }
    hits
}
pub fn signature(function: &MirFunction, ptr: &[bool]) -> FuncSig {
    let mut params = Vec::with_capacity(function.params.len() + 1);
    let mut param_ptrs = Vec::with_capacity(function.params.len());
    for param in &function.params {
        let ty = function
            .vregs
            .get(param.index())
            .map_or(&Ty::Any, |info| &info.ty);
        let is_ptr = ptr.get(param.index()).copied().unwrap_or(false);
        param_ptrs.push(is_ptr);
        let kind = if is_ptr {
            PTR
        } else if matches!(ty, Ty::F32 | Ty::F64) {
            DOUBLE
        } else {
            I64
        };
        params.push(kind);
    }
    let sret = function.sret.is_some();
    if sret {
        params.push(PTR);
    }
    let returns_ptr = ptr.iter().enumerate().any(|(index, is_ptr)| {
        *is_ptr
            && function.blocks.iter().any(|block| {
                matches!(
                    &block.terminator,
                    Some(bpc_mir::MirTerminator::Return(Some(value)))
                        if value.index() == index
                )
            })
    });
    let ret = if sret {
        VOID
    } else if pointer_type(&function.return_type)
        || (matches!(function.return_type, Ty::Any) && returns_ptr)
    {
        PTR
    } else if matches!(function.return_type, Ty::F32 | Ty::F64) {
        DOUBLE
    } else {
        I64
    };
    FuncSig {
        name: crate::context::function_name(function.id),
        params,
        param_ptrs,
        ret,
        sret,
        return_range: function.return_range,
        noalias_return: matches!(function.return_type, Ty::MutRef(_)),
    }
}
pub fn param_attributes(function: &MirFunction, signature: &FuncSig) -> Vec<String> {
    let mut attributes = Vec::new();
    for (index, param) in function.params.iter().enumerate() {
        let ty = function
            .vregs
            .get(param.index())
            .map_or(&Ty::Any, |info| &info.ty);
        let mut parts = Vec::new();
        if matches!(ty, Ty::MutRef(_)) {
            parts.push("noalias".to_owned());
        }
        let pointer = is_slice(ty)
            || (signature.param_ptrs.get(index).copied().unwrap_or(false)
                && !matches!(ty, Ty::Ptr(_)));
        if pointer {
            parts.push("nonnull".to_owned());
            if let Some(align) = pointee_align(ty)
                && align > 1
            {
                parts.push(format!("align {align}"));
            }
        }
        if let Some(bytes) = pointee_bytes(ty) {
            parts.push(format!("dereferenceable({bytes})"));
        } else if let Some(min) = function
            .param_min_lengths
            .get(index)
            .copied()
            .flatten()
            .filter(|min| *min > 0)
            && pointer
        {
            parts.push(format!("dereferenceable({min})"));
        }
        if matches!(signature.params.get(index).copied(), Some(I64 | DOUBLE)) {
            parts.push("noundef".to_owned());
        }
        if signature.params.get(index).copied() == Some(I64)
            && let Some(range) = function.param_ranges.get(index).copied().flatten()
            && let Some(attribute) = range_attribute(range)
        {
            parts.push(attribute);
        }
        attributes.push(parts.join(" "));
    }
    if function.sret.is_some() {
        attributes.push("noalias".to_owned());
    }
    attributes
}
fn is_slice(ty: &Ty) -> bool {
    matches!(ty, Ty::Ref(_) | Ty::MutRef(_)) || matches!(ty, Ty::Array { length: None, .. })
}
fn pointee_align(ty: &Ty) -> Option<u64> {
    match ty {
        Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Ptr(inner) => type_align(inner),
        _ => None,
    }
}

fn type_align(ty: &Ty) -> Option<u64> {
    match ty {
        Ty::Bool => Some(1),
        Ty::Int(kind) => Some(kind.size().min(8)),
        Ty::F32 => Some(4),
        Ty::F64 | Ty::Ref(_) | Ty::MutRef(_) | Ty::Ptr(_) => Some(8),
        Ty::Array { element, .. } => type_align(element),
        _ => None,
    }
}

fn pointee_bytes(ty: &Ty) -> Option<u64> {
    match ty {
        Ty::Ref(inner) | Ty::MutRef(inner) | Ty::Ptr(inner) => inner.fixed_bytes(),
        Ty::Array { .. } | Ty::Vector { .. } => ty.fixed_bytes(),
        _ => None,
    }
}

pub fn return_attributes(function: &MirFunction, signature: &FuncSig) -> String {
    let mut parts = Vec::new();
    if matches!(signature.ret, I64 | DOUBLE) {
        parts.push("noundef".to_owned());
    }
    if matches!(function.return_type, Ty::Ref(_) | Ty::MutRef(_)) {
        parts.push("nonnull".to_owned());
    }
    if signature.ret == I64
        && let Some(range) = function.return_range
        && let Some(attribute) = range_attribute(range)
    {
        parts.push(attribute);
    }
    if signature.noalias_return {
        parts.push("noalias".to_owned());
    }
    parts.join(" ")
}

pub fn function_attributes(function: &MirFunction, secret: bool) -> String {
    let mut attributes = String::new();
    if function.total {
        attributes.push_str(" #0");
    } else if !secret {
        attributes.push_str(" #2");
    }
    if secret {
        attributes.push_str(" #1");
    }
    attributes
}
