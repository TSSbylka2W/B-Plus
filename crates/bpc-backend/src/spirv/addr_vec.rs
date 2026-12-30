use crate::error::BackendError;
use crate::spirv::addr_copy::unit_ty;
use crate::spirv::ctx::{Addr, FuncCtx, vector_component};
use crate::spirv::opcodes::{
    OP_ACCESS_CHAIN, OP_COMPOSITE_CONSTRUCT, OP_COMPOSITE_EXTRACT, OP_LOAD, OP_STORE,
};
use bpc_typecheck::{Ty, VectorElement};

impl FuncCtx<'_> {
    pub fn load_vec_from_addr(
        &mut self,
        address: u32,
        vec_ty: u32,
        element: VectorElement,
        lanes: u32,
    ) -> Result<u32, BackendError> {
        let mut parts = Vec::with_capacity(lanes as usize);
        for lane in 0..lanes {
            parts.push(self.load_lane_from_addr(address, element, lane)?);
        }
        Ok(self.result_op(OP_COMPOSITE_CONSTRUCT, vec_ty, &parts))
    }

    pub fn store_vec_to_addr(
        &mut self,
        address: u32,
        vec_id: u32,
        element: VectorElement,
        lanes: u32,
    ) -> Result<(), BackendError> {
        let comp_ty = vector_component(self.tt, self.em, element);
        for lane in 0..lanes {
            let lane_id = self.const_u32(lane);
            let part = self.result_op(OP_COMPOSITE_EXTRACT, comp_ty, &[vec_id, lane_id]);
            self.store_lane_to_addr(address, element, lane, part)?;
        }
        Ok(())
    }

    pub fn load_lane_from_addr(
        &mut self,
        address: u32,
        element: VectorElement,
        lane: u32,
    ) -> Result<u32, BackendError> {
        let comp_ty = vector_component(self.tt, self.em, element);
        let comp = element_tys(element).0;
        let comp_size = element_tys(element).1;
        let delta = i64::from(lane) * i64::from(comp_size);
        let target = self.addr_of(address)?;
        match &target {
            Addr::Global {
                var,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset,
                ..
            } => {
                if *stride != comp_size {
                    return Err(BackendError::new(
                        "SPIR-V vector load stride does not match component width",
                    ));
                }
                let offset = self.add_const_bytes(*byte_offset, delta);
                let index = self.vector_element_index(offset, *stride)?;
                let ptr = self.vector_ptr(*var, *elem_ptr_ty, index);
                let loaded = self.result_op(OP_LOAD, *elem_ty, &[ptr]);
                Ok(self.bitcast_same(loaded, *elem_ty, comp_ty))
            }
            Addr::Memory {
                var,
                storage,
                byte_offset,
                ..
            } => {
                let offset = self.add_const_bytes(*byte_offset, delta);
                let loaded = self.load_memory_scalar(*var, *storage, offset, &comp)?;
                let loaded_ty = self.value_ty(&comp)?;
                Ok(self.bitcast_same(loaded, loaded_ty, comp_ty))
            }
        }
    }

    pub fn store_lane_to_addr(
        &mut self,
        address: u32,
        element: VectorElement,
        lane: u32,
        value: u32,
    ) -> Result<(), BackendError> {
        let comp_ty = vector_component(self.tt, self.em, element);
        let comp = element_tys(element).0;
        let comp_size = element_tys(element).1;
        let delta = i64::from(lane) * i64::from(comp_size);
        let target = self.addr_of(address)?;
        match &target {
            Addr::Global {
                var,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset,
                ..
            } => {
                if *stride != comp_size {
                    return Err(BackendError::new(
                        "SPIR-V vector store stride does not match component width",
                    ));
                }
                let offset = self.add_const_bytes(*byte_offset, delta);
                let index = self.vector_element_index(offset, *stride)?;
                let stored = self.bitcast_same(value, comp_ty, *elem_ty);
                let ptr = self.vector_ptr(*var, *elem_ptr_ty, index);
                self.em.fn_inst(OP_STORE, &[ptr, stored]);
                Ok(())
            }
            Addr::Memory {
                var,
                storage,
                byte_offset,
                ..
            } => {
                let offset = self.add_const_bytes(*byte_offset, delta);
                self.store_memory_scalar(*var, *storage, offset, &comp, value)
            }
        }
    }

    fn vector_element_index(
        &mut self,
        offset: Option<u32>,
        stride: u32,
    ) -> Result<u32, BackendError> {
        match offset {
            Some(id) => self.shift_right_bytes(id, stride),
            None => Ok(self.const_i64(0)),
        }
    }

    fn vector_ptr(&mut self, var: u32, elem_ptr_ty: u32, index: u32) -> u32 {
        let zero = self.const_u32(0);
        self.result_op(OP_ACCESS_CHAIN, elem_ptr_ty, &[var, zero, index])
    }

    pub fn emit_mem_copy(
        &mut self,
        dest: u32,
        source: u32,
        bytes: u64,
    ) -> Result<(), BackendError> {
        let dest_addr = self.addr_of(dest)?;
        let source_addr = self.addr_of(source)?;
        let width = self.copy_width(&dest_addr, &source_addr, bytes)?;
        let count = bytes / u64::from(width);
        if count > 1024 {
            return Err(BackendError::new("SPIR-V MemCopy is too large to unroll"));
        }
        for index in 0..count {
            let delta = i64::try_from(index * u64::from(width))
                .map_err(|_| BackendError::new("SPIR-V MemCopy offset overflow"))?;
            let (id, id_ty) = self.read_raw(&source_addr, delta, width)?;
            self.write_raw(&dest_addr, delta, width, id, id_ty)?;
        }
        Ok(())
    }

    pub fn emit_zero(&mut self, address: u32, bytes: u64) -> Result<(), BackendError> {
        let target = self.addr_of(address)?;
        let width = Self::zero_width(&target, bytes)?;
        let count = bytes / u64::from(width);
        if count > 1024 {
            return Err(BackendError::new("SPIR-V Zero is too large to unroll"));
        }
        let ty = unit_ty(width)?;
        let ty_id = self.value_ty(&ty)?;
        let width_bits = width * 8;
        let zero = self.tt.const_int(self.em, ty_id, width_bits, 0);
        for index in 0..count {
            let delta = i64::try_from(index * u64::from(width))
                .map_err(|_| BackendError::new("SPIR-V Zero offset overflow"))?;
            self.write_raw(&target, delta, width, zero, ty_id)?;
        }
        Ok(())
    }

    fn zero_width(target: &Addr, bytes: u64) -> Result<u32, BackendError> {
        let width = match target {
            Addr::Global { stride, .. } => *stride,
            Addr::Memory { .. } => {
                if bytes.is_multiple_of(4) {
                    4
                } else if bytes.is_multiple_of(2) {
                    2
                } else {
                    1
                }
            }
        };
        if width == 0 || !bytes.is_multiple_of(u64::from(width)) {
            return Err(BackendError::new(
                "SPIR-V Zero size does not match target element width",
            ));
        }
        Ok(width)
    }
}

fn element_tys(element: VectorElement) -> (Ty, u32) {
    match element {
        VectorElement::F32 => (Ty::F32, 4),
        VectorElement::F64 => (Ty::F64, 8),
        VectorElement::Int(kind) => (Ty::Int(kind), kind.bits() / 8),
    }
}
