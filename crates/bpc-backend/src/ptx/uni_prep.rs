use crate::ptx::types::is_pointer;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirInstr};
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;
use std::fmt::Write;
use std::hash::BuildHasher;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Space {
    Global,
    Local,
    Shared,
}

impl Space {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Local => "local",
            Self::Shared => "shared",
        }
    }
}

pub fn compute_spaces<S: BuildHasher>(
    function: &MirFunction,
    targets: &[Option<FunctionId>],
    builtins: &HashMap<FunctionId, BuiltinFunction, S>,
) -> HashMap<usize, Space> {
    let mut spaces: HashMap<usize, Space> = HashMap::new();
    for param in &function.params {
        if is_pointer(&super::types::vreg_ty(function, *param)) {
            spaces.insert(param.index(), Space::Global);
        }
    }
    loop {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                changed |= propagate_instr(instr, &mut spaces, targets, builtins);
            }
        }
        if !changed {
            return spaces;
        }
    }
}

fn propagate_instr<S: BuildHasher>(
    instr: &MirInstr,
    spaces: &mut HashMap<usize, Space>,
    targets: &[Option<FunctionId>],
    builtins: &HashMap<FunctionId, BuiltinFunction, S>,
) -> bool {
    match instr {
        MirInstr::SlotAddr { dest, .. } => set_space(spaces, dest.index(), Space::Local),
        MirInstr::Call {
            dest: Some(dest),
            callee,
            ..
        } => {
            let kind = targets
                .get(callee.index())
                .copied()
                .flatten()
                .and_then(|id| builtins.get(&id).copied());
            if kind == Some(BuiltinFunction::GpuSharedBase) {
                set_space(spaces, dest.index(), Space::Shared)
            } else {
                false
            }
        }
        MirInstr::Copy { dest, source }
        | MirInstr::Cast {
            dest,
            operand: source,
            ..
        } => copy_space(spaces, source.index(), dest.index()),
        MirInstr::Index { dest, base, .. } | MirInstr::Offset { dest, base, .. } => {
            copy_space(spaces, base.index(), dest.index())
        }
        MirInstr::Binary {
            dest,
            op: bpc_parser::ast::BinaryOp::Add | bpc_parser::ast::BinaryOp::Subtract,
            left,
            right,
        } => {
            copy_space(spaces, left.index(), dest.index())
                || copy_space(spaces, right.index(), dest.index())
        }
        MirInstr::Load { dest, address, ty }
            if is_pointer(ty) && spaces.get(&address.index()).copied() == Some(Space::Shared) =>
        {
            copy_space(spaces, address.index(), dest.index())
        }
        _ => false,
    }
}

fn set_space(spaces: &mut HashMap<usize, Space>, index: usize, space: Space) -> bool {
    if spaces.get(&index).copied() == Some(space) {
        return false;
    }
    spaces.insert(index, space);
    true
}

fn copy_space(spaces: &mut HashMap<usize, Space>, source: usize, dest: usize) -> bool {
    let Some(&space) = spaces.get(&source) else {
        return false;
    };
    if space == Space::Global || spaces.get(&dest).copied() == Some(space) {
        return false;
    }
    spaces.insert(dest, space);
    true
}

pub fn global_symbol(kernel: &str, index: usize) -> String {
    format!("__gpu_global_{kernel}_{index}")
}

pub fn param_decl(ty: &Ty, index: usize) -> String {
    let ptx = match ty {
        Ty::F32 => ".f32",
        Ty::F64 => ".f64",
        _ if super::types::is_64(ty) => ".u64",
        _ => ".u32",
    };
    format!(".param {ptx} p_arg_{index}")
}

pub fn param_load(ty: &Ty, index: usize, target: &str) -> String {
    let op = match ty {
        Ty::F32 => "ld.param.f32",
        Ty::F64 => "ld.param.f64",
        _ if super::types::is_64(ty) => "ld.param.u64",
        _ => "ld.param.u32",
    };
    format!("    {op} {target}, [p_arg_{index}];\n")
}

pub fn emit_narrow_normalize(out: &mut String, ty: &Ty, target: &str) {
    match ty {
        Ty::Int(IntKind::I8) => {
            let _ = writeln!(
                out,
                "    and.b32 {target}, {target}, 255;\n    shl.b32 {target}, {target}, 24;\n    shr.s32 {target}, {target}, 24;"
            );
        }
        Ty::Int(IntKind::U8) => {
            let _ = writeln!(out, "    and.b32 {target}, {target}, 255;");
        }
        Ty::Int(IntKind::I16) => {
            let _ = writeln!(
                out,
                "    and.b32 {target}, {target}, 65535;\n    shl.b32 {target}, {target}, 16;\n    shr.s32 {target}, {target}, 16;"
            );
        }
        Ty::Int(IntKind::U16) => {
            let _ = writeln!(out, "    and.b32 {target}, {target}, 65535;");
        }
        _ => {}
    }
}
