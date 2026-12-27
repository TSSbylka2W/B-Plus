use crate::error::BackendError;
use crate::spirv::emitter::Emitter;
use crate::spirv::opcodes::*;
use crate::spirv::types::TypeTable;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::MirFunction;
use bpc_typecheck::{IntKind, Ty, VectorElement};
use std::collections::HashMap;

#[derive(Clone)]
pub(crate) struct Val {
    pub id: u32,
    pub ty: u32,
}

#[derive(Clone)]
pub(crate) enum Addr {
    Global {
        var: u32,
        elem: Ty,
        elem_ty: u32,
        elem_ptr_ty: u32,
        stride: u32,
        byte_offset: Option<u32>,
    },
    Memory {
        var: u32,
        storage: u32,
        capacity: u32,
        byte_offset: Option<u32>,
    },
}

pub(crate) struct ValueVar {
    pub var: u32,
    pub ty: u32,
}

pub(crate) struct SlotVar {
    pub var: u32,
    pub bytes: u32,
}

pub(crate) struct BuiltinUsage {
    pub local_id: bool,
    pub workgroup_id: bool,
    pub num_workgroups: bool,
    pub shared: bool,
}

pub(crate) struct FuncCtx<'a> {
    pub em: &'a mut Emitter,
    pub tt: &'a mut TypeTable,
    pub function: &'a MirFunction,
    pub builtins: &'a HashMap<FunctionId, BuiltinFunction>,
    pub targets: &'a [Option<FunctionId>],
    pub local_size: [u32; 3],
    pub addr: HashMap<u32, Addr>,
    pub vars: HashMap<u32, ValueVar>,
    pub slots: Vec<SlotVar>,
    pub interface: Vec<u32>,
    pub void_ty: u32,
    pub bool_ty: u32,
    pub u32_ty: u32,
    pub i64_ty: u32,
    pub f32_ty: u32,
    pub local_id_var: Option<u32>,
    pub workgroup_id_var: Option<u32>,
    pub num_workgroups_var: Option<u32>,
    pub shared_var: Option<u32>,
}

pub(crate) fn spv_ty(
    tt: &mut TypeTable,
    em: &mut Emitter,
    ty: &Ty,
) -> Result<u32, BackendError> {
    match ty {
        Ty::Int(kind) => Ok(tt.int(em, kind.bits(), kind.is_signed())),
        Ty::F32 => Ok(tt.float(em, 32)),
        Ty::F64 => Ok(tt.float(em, 64)),
        Ty::Bool => Ok(tt.bool_ty(em)),
        Ty::Void => Ok(tt.void(em)),
        Ty::Vector { element, lanes } => {
            let count = u32::from(*lanes);
            if !(2..=4).contains(&count) {
                return Err(BackendError::new(format!(
                    "unsupported vector lane count {count} in SPIR-V value position"
                )));
            }
            let component = vector_component(tt, em, *element);
            Ok(tt.vector(em, component, count))
        }
        _ => Err(BackendError::new(format!(
            "unsupported type `{ty:?}` in SPIR-V value position"
        ))),
    }
}

pub(crate) fn vector_component(tt: &mut TypeTable, em: &mut Emitter, element: VectorElement) -> u32 {
    match element {
        VectorElement::Int(kind) => tt.int(em, kind.bits(), kind.is_signed()),
        VectorElement::F32 => tt.float(em, 32),
        VectorElement::F64 => tt.float(em, 64),
    }
}

pub(crate) fn pointee(ty: &Ty) -> Option<&Ty> {
    match ty {
        Ty::Ptr(inner) | Ty::Ref(inner) | Ty::MutRef(inner) => Some(inner),
        _ => None,
    }
}

pub(crate) fn byte_size(ty: &Ty) -> Result<u32, BackendError> {
    match ty {
        Ty::Int(kind) => Ok(kind.bits() / 8),
        Ty::F32 => Ok(4),
        Ty::F64 => Ok(8),
        Ty::Bool => Ok(4),
        Ty::Vector { element, lanes } => {
            let size = match element {
                VectorElement::Int(kind) => kind.bits() / 8,
                VectorElement::F32 => 4,
                VectorElement::F64 => 8,
            };
            Ok(size.saturating_mul(u32::from(*lanes)))
        }
        Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) => Ok(8),
        _ => Err(BackendError::new(format!(
            "cannot compute SPIR-V byte size for `{ty:?}`"
        ))),
    }
}

pub(crate) fn vreg_id(vreg: bpc_mir::MirVReg) -> Result<u32, BackendError> {
    u32::try_from(vreg.index())
        .map_err(|_| BackendError::new("MIR vreg index exceeds SPIR-V id range"))
}

pub(crate) fn int_ty(kind: IntKind) -> Ty {
    Ty::Int(kind)
}

impl<'a> FuncCtx<'a> {
    pub(crate) fn vreg_ty(&self, index: u32) -> Result<Ty, BackendError> {
        let idx = usize::try_from(index).unwrap_or(usize::MAX);
        self.function
            .vregs
            .get(idx)
            .map(|info| info.ty.clone())
            .ok_or_else(|| BackendError::new(format!("missing MIR vreg %{index}")))
    }

    pub(crate) fn result_op(&mut self, opcode: u32, ty: u32, operands: &[u32]) -> u32 {
        let id = self.em.id();
        let mut words = Vec::with_capacity(operands.len() + 2);
        words.push(ty);
        words.push(id);
        words.extend_from_slice(operands);
        self.em.fn_inst(opcode, &words);
        id
    }

    pub(crate) fn load_var(&mut self, index: u32) -> Result<Val, BackendError> {
        let Some(var) = self.vars.get(&index) else {
            return Err(BackendError::new(format!(
                "MIR vreg %{index} has no SPIR-V variable"
            )));
        };
        let (ptr, ty) = (var.var, var.ty);
        let id = self.result_op(OP_LOAD, ty, &[ptr]);
        Ok(Val { id, ty })
    }

    pub(crate) fn store_var(&mut self, index: u32, value: u32) -> Result<(), BackendError> {
        let Some(var) = self.vars.get(&index) else {
            return Err(BackendError::new(format!(
                "MIR vreg %{index} has no SPIR-V variable"
            )));
        };
        self.em.fn_inst(OP_STORE, &[var.var, value]);
        Ok(())
    }

    pub(crate) fn has_var(&self, index: u32) -> bool {
        self.vars.contains_key(&index)
    }

    pub(crate) fn addr_of(&self, index: u32) -> Result<Addr, BackendError> {
        self.addr
            .get(&index)
            .cloned()
            .ok_or_else(|| BackendError::new(format!("MIR vreg %{index} is not an address")))
    }

    pub(crate) fn const_i64(&mut self, value: i64) -> u32 {
        let ty = self.i64_ty;
        let bits = u64::from_ne_bytes(value.to_ne_bytes());
        self.tt.const_int(self.em, ty, 64, bits)
    }

    pub(crate) fn const_u32(&mut self, value: u32) -> u32 {
        self.tt.const_u32(self.em, value)
    }

    pub(crate) fn const_f32(&mut self, value: f32) -> u32 {
        self.tt.const_f32(self.em, value.to_bits())
    }

    pub(crate) fn emit_add_i64(&mut self, left: u32, right: u32) -> u32 {
        let ty = self.i64_ty;
        self.result_op(OP_I_ADD, ty, &[left, right])
    }

    pub(crate) fn emit_sub_i64(&mut self, left: u32, right: u32) -> u32 {
        let ty = self.i64_ty;
        self.result_op(OP_I_SUB, ty, &[left, right])
    }

    pub(crate) fn add_const_bytes(&mut self, base: Option<u32>, delta: i64) -> Option<u32> {
        if delta == 0 && base.is_none() {
            return None;
        }
        let constant = self.const_i64(delta);
        match base {
            Some(id) => Some(self.emit_add_i64(id, constant)),
            None => Some(constant),
        }
    }

    pub(crate) fn to_i64(&mut self, value: Val, mir: &Ty) -> Result<u32, BackendError> {
        let target = self.i64_ty;
        let Ty::Int(kind) = mir else {
            return Err(BackendError::new("SPIR-V index is not an integer"));
        };
        if kind.bits() == 64 {
            if kind.is_signed() {
                return Ok(value.id);
            }
            return Ok(self.result_op(OP_BITCAST, target, &[value.id]));
        }
        let opcode = if kind.is_signed() { OP_S_CONVERT } else { OP_U_CONVERT };
        Ok(self.result_op(opcode, target, &[value.id]))
    }

    pub(crate) fn load_i64_value(&mut self, vreg: u32) -> Result<u32, BackendError> {
        let mir = self.vreg_ty(vreg)?;
        let value = self.load_var(vreg)?;
        self.to_i64(value, &mir)
    }

    pub(crate) fn bitcast_same(&mut self, value: u32, from_ty: u32, to_ty: u32) -> u32 {
        if from_ty == to_ty {
            return value;
        }
        self.result_op(OP_BITCAST, to_ty, &[value])
    }

    pub(crate) fn log2_exact(value: u32) -> Result<u32, BackendError> {
        if value == 0 || !value.is_power_of_two() {
            return Err(BackendError::new("SPIR-V byte stride must be a power of two"));
        }
        Ok(value.trailing_zeros())
    }

    pub(crate) fn shift_right_bytes(&mut self, offset: u32, stride: u32) -> Result<u32, BackendError> {
        let shift = Self::log2_exact(stride)?;
        if shift == 0 {
            return Ok(offset);
        }
        let ty = self.i64_ty;
        let amount = self.const_i64(i64::from(shift));
        Ok(self.result_op(OP_SHIFT_RIGHT_LOGICAL, ty, &[offset, amount]))
    }
}
