use crate::error::BackendError;
use crate::spirv::ctx::{Addr, FuncCtx, spv_ty};
use bpc_typecheck::{IntKind, Ty};

impl FuncCtx<'_> {
    pub fn read_raw(
        &mut self,
        addr: &Addr,
        delta: i64,
        width: u32,
    ) -> Result<(u32, u32), BackendError> {
        match addr {
            Addr::Global {
                var,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset,
                ..
            } => {
                if *stride != width {
                    return Err(BackendError::new(format!(
                        "SPIR-V copy width {width} does not match buffer stride {stride}"
                    )));
                }
                let offset = self.add_const_bytes(*byte_offset, delta);
                let index = self.element_index(offset, *stride)?;
                let id = self.load_global(*var, *elem_ptr_ty, *elem_ty, index);
                Ok((id, *elem_ty))
            }
            Addr::Memory {
                var,
                storage,
                byte_offset,
                ..
            } => {
                let offset = self.add_const_bytes(*byte_offset, delta);
                let ty = unit_ty(width)?;
                let id = self.load_memory_scalar(*var, *storage, offset, &ty)?;
                let ty_id = spv_ty(self.tt, self.em, &ty)?;
                Ok((id, ty_id))
            }
        }
    }

    pub fn write_raw(
        &mut self,
        addr: &Addr,
        delta: i64,
        width: u32,
        id: u32,
        id_ty: u32,
    ) -> Result<(), BackendError> {
        match addr {
            Addr::Global {
                var,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset,
                ..
            } => {
                if *stride != width {
                    return Err(BackendError::new(format!(
                        "SPIR-V copy width {width} does not match buffer stride {stride}"
                    )));
                }
                let offset = self.add_const_bytes(*byte_offset, delta);
                let index = self.element_index(offset, *stride)?;
                let stored = self.coerce_stored(id, id_ty, *elem_ty);
                self.store_global(*var, *elem_ptr_ty, index, stored);
                Ok(())
            }
            Addr::Memory {
                var,
                storage,
                byte_offset,
                ..
            } => {
                let offset = self.add_const_bytes(*byte_offset, delta);
                let ty = unit_ty(width)?;
                let expected_ty = spv_ty(self.tt, self.em, &ty)?;
                let stored = self.coerce_stored(id, id_ty, expected_ty);
                self.store_memory_scalar(*var, *storage, offset, &ty, stored)
            }
        }
    }

    pub fn copy_width(
        &mut self,
        first: &Addr,
        second: &Addr,
        bytes: u64,
    ) -> Result<u32, BackendError> {
        let candidate = match (first, second) {
            (Addr::Global { stride, .. }, _) | (_, Addr::Global { stride, .. }) => *stride,
            _ => {
                if bytes.is_multiple_of(4) {
                    4
                } else {
                    1
                }
            }
        };
        if candidate == 0 || !bytes.is_multiple_of(u64::from(candidate)) {
            return Err(BackendError::new(format!(
                "SPIR-V memory operation of {bytes} bytes is not divisible by stride {candidate}"
            )));
        }
        let stride_aligned = |addr: &Addr| match addr {
            Addr::Global { stride, .. } => *stride == candidate,
            Addr::Memory { byte_offset, .. } => {
                byte_offset.is_none() || candidate.is_power_of_two()
            }
        };
        if !stride_aligned(first) || !stride_aligned(second) {
            return Err(BackendError::new(
                "SPIR-V memory operation has mismatched element widths",
            ));
        }
        Ok(candidate)
    }
}

pub fn unit_ty(width: u32) -> Result<Ty, BackendError> {
    Ok(match width {
        1 => Ty::Int(IntKind::U8),
        2 => Ty::Int(IntKind::U16),
        4 => Ty::Int(IntKind::U32),
        8 => Ty::Int(IntKind::U64),
        other => {
            return Err(BackendError::new(format!(
                "unsupported SPIR-V byte width {other}"
            )));
        }
    })
}
