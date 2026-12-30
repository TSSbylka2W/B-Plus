use crate::error::BackendError;
use crate::gpu_fma::FmaPlan;
use crate::spirv::emitter::Emitter;
use crate::spirv::opcodes::{
    OP_BITCAST, OP_I_ADD, OP_LOAD, OP_S_CONVERT, OP_SHIFT_RIGHT_LOGICAL, OP_STORE, OP_U_CONVERT,
};
use crate::spirv::types::TypeTable;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_mir::{MirFunction, MirGlobal};
use bpc_typecheck::{Ty, VectorElement};
use std::collections::HashMap;

#[derive(Clone)]
pub struct Val {
    pub id: u32,
    pub ty: u32,
}

#[derive(Clone)]
pub enum Addr {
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

pub struct ValueVar {
    pub var: u32,
    pub ty: u32,
}

pub struct SlotVar {
    pub var: u32,
    pub bytes: u32,
}

#[derive(Clone, Copy)]
pub struct BuiltinUsage {
    flags: u8,
}

impl Default for BuiltinUsage {
    fn default() -> Self {
        Self::new()
    }
}

impl BuiltinUsage {
    pub const LOCAL_ID: u8 = 1;
    pub const WORKGROUP_ID: u8 = 2;
    pub const NUM_WORKGROUPS: u8 = 4;
    pub const SHARED: u8 = 8;
    pub const SUBGROUP_LOCAL_ID: u8 = 16;

    pub const fn new() -> Self {
        Self { flags: 0 }
    }

    pub fn set(&mut self, flag: u8) {
        self.flags |= flag;
    }

    pub const fn has(self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

pub struct FuncCtx<'a> {
    pub em: &'a mut Emitter,
    pub tt: &'a mut TypeTable,
    pub function: &'a MirFunction,
    pub builtins: &'a HashMap<FunctionId, BuiltinFunction>,
    pub targets: &'a [Option<FunctionId>],
    pub globals: &'a [MirGlobal],
    pub fma: FmaPlan,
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
    pub subgroup_local_id_var: Option<u32>,
}

pub fn spv_ty(tt: &mut TypeTable, em: &mut Emitter, ty: &Ty) -> Result<u32, BackendError> {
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

pub fn vector_component(tt: &mut TypeTable, em: &mut Emitter, element: VectorElement) -> u32 {
    match element {
        VectorElement::Int(kind) => tt.int(em, kind.bits(), kind.is_signed()),
        VectorElement::F32 => tt.float(em, 32),
        VectorElement::F64 => tt.float(em, 64),
    }
}

pub fn pointee(ty: &Ty) -> Option<&Ty> {
    match ty {
        Ty::Ptr(inner) | Ty::Ref(inner) | Ty::MutRef(inner) => Some(inner),
        _ => None,
    }
}

pub fn byte_size(ty: &Ty) -> Result<u32, BackendError> {
    match ty {
        Ty::Int(kind) => Ok(kind.bits() / 8),
        Ty::F32 | Ty::Bool => Ok(4),
        Ty::F64 | Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_) => Ok(8),
        Ty::Vector { element, lanes } => {
            let size = match element {
                VectorElement::Int(kind) => kind.bits() / 8,
                VectorElement::F32 => 4,
                VectorElement::F64 => 8,
            };
            Ok(size.saturating_mul(u32::from(*lanes)))
        }
        _ => Err(BackendError::new(format!(
            "cannot compute SPIR-V byte size for `{ty:?}`"
        ))),
    }
}

pub fn vreg_id(vreg: bpc_mir::MirVReg) -> Result<u32, BackendError> {
    u32::try_from(vreg.index())
        .map_err(|_| BackendError::new("MIR vreg index exceeds SPIR-V id range"))
}
mod ctx_ext1;
