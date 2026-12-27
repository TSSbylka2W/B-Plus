use crate::error::BackendError;
use crate::spirv::ctx::{FuncCtx, spv_ty};
use crate::spirv::opcodes::*;
use bpc_typecheck::{IntKind, Ty};

impl FuncCtx<'_> {
    pub(crate) fn scalar_width(ty: &Ty) -> Result<u32, BackendError> {
        match ty {
            Ty::Bool => Ok(1),
            Ty::F32 => Ok(4),
            Ty::F64 => Ok(8),
            Ty::Int(kind) => Ok(kind.bits() / 8),
            other => Err(BackendError::new(format!(
                "unsupported scalar memory type `{other:?}` in SPIR-V"
            ))),
        }
    }

    pub(crate) fn value_to_u32_bits(&mut self, value: u32, ty: &Ty) -> Result<u32, BackendError> {
        let u32_ty = self.u32_ty;
        match ty {
            Ty::Bool => {
                let one = self.const_u32(1);
                let zero = self.const_u32(0);
                Ok(self.result_op(OP_SELECT, u32_ty, &[value, one, zero]))
            }
            Ty::F32 | Ty::Int(IntKind::I32 | IntKind::U32) => {
                Ok(self.bitcast_same(value, spv_ty(self.tt, self.em, ty)?, u32_ty))
            }
            Ty::Int(IntKind::I8 | IntKind::U8 | IntKind::I16 | IntKind::U16) => {
                Ok(self.result_op(OP_U_CONVERT, u32_ty, &[value]))
            }
            other => Err(BackendError::new(format!(
                "cannot convert `{other:?}` to 32-bit bits in SPIR-V"
            ))),
        }
    }

    pub(crate) fn bits_u32_to_value(
        &mut self,
        bits: u32,
        ty: &Ty,
    ) -> Result<u32, BackendError> {
        let u32_ty = self.u32_ty;
        match ty {
            Ty::Bool => {
                let zero = self.const_u32(0);
                Ok(self.result_op(OP_I_NOT_EQUAL, self.bool_ty, &[bits, zero]))
            }
            Ty::F32 | Ty::Int(IntKind::I32 | IntKind::U32) => {
                let target = spv_ty(self.tt, self.em, ty)?;
                Ok(self.bitcast_same(bits, u32_ty, target))
            }
            Ty::Int(IntKind::I8 | IntKind::U8) => {
                let narrow = self.tt.int(self.em, 8, false);
                let truncated = self.result_op(OP_U_CONVERT, narrow, &[bits]);
                let target = spv_ty(self.tt, self.em, ty)?;
                Ok(self.bitcast_same(truncated, narrow, target))
            }
            Ty::Int(IntKind::I16 | IntKind::U16) => {
                let narrow = self.tt.int(self.em, 16, false);
                let truncated = self.result_op(OP_U_CONVERT, narrow, &[bits]);
                let target = spv_ty(self.tt, self.em, ty)?;
                Ok(self.bitcast_same(truncated, narrow, target))
            }
            other => Err(BackendError::new(format!(
                "cannot build `{other:?}` from 32-bit bits in SPIR-V"
            ))),
        }
    }

    pub(crate) fn value_to_i64_bits(&mut self, value: u32, ty: &Ty) -> Result<u32, BackendError> {
        let i64_ty = self.i64_ty;
        match ty {
            Ty::F64 | Ty::Int(IntKind::I64 | IntKind::U64) => {
                Ok(self.bitcast_same(value, spv_ty(self.tt, self.em, ty)?, i64_ty))
            }
            other => Err(BackendError::new(format!(
                "cannot convert `{other:?}` to 64-bit bits in SPIR-V"
            ))),
        }
    }

    pub(crate) fn bits_i64_to_value(
        &mut self,
        bits: u32,
        ty: &Ty,
    ) -> Result<u32, BackendError> {
        let target = spv_ty(self.tt, self.em, ty)?;
        Ok(self.bitcast_same(bits, self.i64_ty, target))
    }

    pub(crate) fn mask_u32(&mut self, width: u32) -> u32 {
        let bits = if width >= 4 { u32::MAX } else { (1u32 << (width * 8)) - 1 };
        self.const_u32(bits)
    }

    pub(crate) fn mask_i64(&mut self, width: u32) -> u32 {
        let bits = if width >= 8 {
            u64::MAX
        } else {
            (1u64 << (width * 8)) - 1
        };
        let ty = self.i64_ty;
        self.tt.const_int(self.em, ty, 64, bits)
    }

    pub(crate) fn emit_u32_shift(
        &mut self,
        opcode: u32,
        value: u32,
        amount: u32,
    ) -> u32 {
        let ty = self.u32_ty;
        self.result_op(opcode, ty, &[value, amount])
    }

    pub(crate) fn emit_i64_shift(
        &mut self,
        opcode: u32,
        value: u32,
        amount: u32,
    ) -> u32 {
        let ty = self.i64_ty;
        self.result_op(opcode, ty, &[value, amount])
    }
}
