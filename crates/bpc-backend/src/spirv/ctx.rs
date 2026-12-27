use crate::error::BackendError;
use crate::spirv::emitter::Emitter;
use crate::spirv::opcodes::*;
use crate::spirv::types::TypeTable;
use bpc_mir::{MirFunction, MirVReg};
use bpc_typecheck::{Ty, VectorElement};
use std::collections::HashMap;

#[derive(Clone)]
pub(crate) struct Val {
    pub id: u32,
    pub ty: u32,
}

#[derive(Clone)]
pub(crate) struct IndexVal {
    pub id: u32,
    pub mir: Ty,
}

#[derive(Clone)]
pub(crate) enum Addr {
    Global {
        var: u32,
        elem: Ty,
        elem_ty: u32,
        elem_ptr_ty: u32,
        stride: u32,
        index: Option<IndexVal>,
    },
    Slot {
        var: u32,
        bytes: u32,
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

pub(crate) struct FuncCtx<'a> {
    pub em: &'a mut Emitter,
    pub tt: &'a mut TypeTable,
    pub function: &'a MirFunction,
    pub addr: HashMap<u32, Addr>,
    pub vars: HashMap<u32, ValueVar>,
    pub slots: Vec<SlotVar>,
    pub interface: Vec<u32>,
    pub void_ty: u32,
    pub bool_ty: u32,
    pub u32_ty: u32,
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
                    "unsupported vector lane count {count} in SPIR-V"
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

fn vector_component(tt: &mut TypeTable, em: &mut Emitter, element: VectorElement) -> u32 {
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

pub(crate) fn vreg_id(vreg: MirVReg) -> Result<u32, BackendError> {
    u32::try_from(vreg.index())
        .map_err(|_| BackendError::new("MIR vreg index exceeds SPIR-V id range"))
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

    pub(crate) fn addr_of(&self, index: u32) -> Result<Addr, BackendError> {
        self.addr
            .get(&index)
            .cloned()
            .ok_or_else(|| BackendError::new(format!("MIR vreg %{index} is not an address")))
    }
}
