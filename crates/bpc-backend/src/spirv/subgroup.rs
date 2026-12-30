use crate::error::BackendError;
use crate::spirv::ctx::{Addr, FuncCtx, vector_component, vreg_id};
use crate::spirv::opcodes::{
    CAP_GROUP_NON_UNIFORM, CAP_GROUP_NON_UNIFORM_BALLOT, CAP_GROUP_NON_UNIFORM_SHUFFLE,
    CAP_GROUP_NON_UNIFORM_SHUFFLE_RELATIVE, OP_ACCESS_CHAIN, OP_BITWISE_AND, OP_COMPOSITE_EXTRACT,
    OP_GROUP_NON_UNIFORM_BALLOT, OP_GROUP_NON_UNIFORM_SHUFFLE_DOWN, OP_I_ADD, OP_I_MUL,
    OP_I_NOT_EQUAL, OP_LOAD, OP_S_LESS_THAN, OP_SELECT, OP_SHIFT_RIGHT_LOGICAL, OP_U_CONVERT,
    SCOPE_SUBGROUP,
};
use bpc_mir::MirVReg;
use bpc_typecheck::{Ty, VectorElement};

fn component_ty(element: VectorElement) -> Ty {
    match element {
        VectorElement::F32 => Ty::F32,
        VectorElement::F64 => Ty::F64,
        VectorElement::Int(kind) => Ty::Int(kind),
    }
}

fn arg_id(args: &[MirVReg], index: usize) -> Result<u32, BackendError> {
    args.get(index)
        .copied()
        .map(vreg_id)
        .transpose()?
        .ok_or_else(|| BackendError::new("SPIR-V subgroup argument missing"))
}

impl FuncCtx<'_> {
    fn subgroup_lane(&mut self) -> Result<u32, BackendError> {
        let var = self
            .subgroup_local_id_var
            .ok_or_else(|| BackendError::new("SPIR-V subgroup lane input is missing"))?;
        let u32_ty = self.u32_ty;
        Ok(self.result_op(OP_LOAD, u32_ty, &[var]))
    }

    fn ballot_mask(&mut self, predicate: u32) -> u32 {
        self.em.capability(CAP_GROUP_NON_UNIFORM);
        self.em.capability(CAP_GROUP_NON_UNIFORM_BALLOT);
        let scope = self.const_u32(SCOPE_SUBGROUP);
        let ballot_ty = self.tt.vector(self.em, self.u32_ty, 4);
        let ballot = self.result_op(OP_GROUP_NON_UNIFORM_BALLOT, ballot_ty, &[scope, predicate]);
        let zero = self.const_u32(0);
        let u32_ty = self.u32_ty;
        self.result_op(OP_COMPOSITE_EXTRACT, u32_ty, &[ballot, zero])
    }

    fn shuffle_down(&mut self, value: u32, ty: u32, delta: u32) -> u32 {
        self.em.capability(CAP_GROUP_NON_UNIFORM);
        self.em.capability(CAP_GROUP_NON_UNIFORM_SHUFFLE);
        self.em.capability(CAP_GROUP_NON_UNIFORM_SHUFFLE_RELATIVE);
        let scope = self.const_u32(SCOPE_SUBGROUP);
        let delta = self.const_u32(delta);
        self.result_op(
            OP_GROUP_NON_UNIFORM_SHUFFLE_DOWN,
            ty,
            &[scope, value, delta],
        )
    }

    fn load_lane_dynamic(
        &mut self,
        address: u32,
        element: VectorElement,
        lane: u32,
    ) -> Result<u32, BackendError> {
        let comp = component_ty(element);
        let comp_ty = vector_component(self.tt, self.em, element);
        let size = u32::try_from(element.size())
            .map_err(|_| BackendError::new("SPIR-V vector element width overflow"))?;
        let lane64 = self.result_op(OP_U_CONVERT, self.i64_ty, &[lane]);
        let size64 = self.const_i64(i64::from(size));
        let delta = self.result_op(OP_I_MUL, self.i64_ty, &[lane64, size64]);
        let target = self.addr_of(address)?;
        match target {
            Addr::Global {
                var,
                elem_ty,
                elem_ptr_ty,
                stride,
                byte_offset,
                ..
            } => {
                if stride != size {
                    return Err(BackendError::new(
                        "SPIR-V subgroup vector stride does not match element width",
                    ));
                }
                let offset = Some(byte_offset.map_or(delta, |base| self.emit_add_i64(base, delta)));
                let index = match offset {
                    Some(id) => self.shift_right_bytes(id, stride)?,
                    None => self.const_i64(0),
                };
                let zero = self.const_u32(0);
                let ptr = self.result_op(OP_ACCESS_CHAIN, elem_ptr_ty, &[var, zero, index]);
                let loaded = self.result_op(OP_LOAD, elem_ty, &[ptr]);
                Ok(self.bitcast_same(loaded, elem_ty, comp_ty))
            }
            Addr::Memory {
                var,
                storage,
                byte_offset,
                ..
            } => {
                let offset =
                    byte_offset.map_or(Some(delta), |base| Some(self.emit_add_i64(base, delta)));
                let loaded = self.load_memory_scalar(var, storage, offset, &comp)?;
                let loaded_ty = self.value_ty(&comp)?;
                Ok(self.bitcast_same(loaded, loaded_ty, comp_ty))
            }
        }
    }

    pub(super) fn emit_simd_movemask_subgroup(
        &mut self,
        dest: u32,
        left: u32,
        element: VectorElement,
    ) -> Result<(), BackendError> {
        let lane = self.subgroup_lane()?;
        let value = self.load_lane_dynamic(left, element, lane)?;
        let comp = component_ty(element);
        let pred = if element.size() == 8 {
            let bits = self.value_to_i64_bits(value, &comp)?;
            let shift = self.const_i64(63);
            let shifted = self.emit_i64_shift(OP_SHIFT_RIGHT_LOGICAL, bits, shift);
            let zero = self.const_i64(0);
            self.result_op(OP_I_NOT_EQUAL, self.bool_ty, &[shifted, zero])
        } else {
            let bits = self.value_to_u32_bits(value, &comp)?;
            let shift_bits = u32::try_from(element.size() * 8 - 1)
                .map_err(|_| BackendError::new("SPIR-V vector element width overflow"))?;
            let shift = self.const_u32(shift_bits);
            let shifted = self.emit_u32_shift(OP_SHIFT_RIGHT_LOGICAL, bits, shift);
            let zero = self.const_u32(0);
            self.result_op(OP_I_NOT_EQUAL, self.bool_ty, &[shifted, zero])
        };
        let mask32 = self.ballot_mask(pred);
        let i64_ty = self.i64_ty;
        let mask64 = self.result_op(OP_U_CONVERT, i64_ty, &[mask32]);
        self.store_var(dest, mask64)
    }

    pub(super) fn emit_simd_reduce_max_subgroup(
        &mut self,
        dest: u32,
        left: u32,
        element: VectorElement,
    ) -> Result<(), BackendError> {
        let lane = self.subgroup_lane()?;
        let comp_ty = vector_component(self.tt, self.em, element);
        let mut best = self.load_lane_dynamic(left, element, lane)?;
        for delta in [16_u32, 8, 4, 2, 1] {
            let other = self.shuffle_down(best, comp_ty, delta);
            best = self.simd_max_value(element, comp_ty, best, other);
        }
        self.store_var(dest, best)
    }

    pub(super) fn emit_parallel_batch(
        &mut self,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let result = dest
            .map(vreg_id)
            .transpose()?
            .ok_or_else(|| BackendError::new("GPU parallel_batch result vreg is missing"))?;
        let count_id = arg_id(args, 0)?;
        let count = self.load_i64_value(count_id)?;
        let _workers = arg_id(args, 1)?;
        let lane = self.subgroup_lane()?;
        let local_var = self
            .local_id_var
            .ok_or_else(|| BackendError::new("GPU parallel_batch requires local id input"))?;
        let vec3 = self.tt.vector(self.em, self.u32_ty, 3);
        let local_vec = self.result_op(OP_LOAD, vec3, &[local_var]);
        let zero32 = self.const_u32(0);
        let u32_ty = self.u32_ty;
        let local = self.result_op(OP_COMPOSITE_EXTRACT, u32_ty, &[local_vec, zero32]);
        let five = self.const_u32(5);
        let warp = self.emit_u32_shift(OP_SHIFT_RIGHT_LOGICAL, local, five);
        let thirty_two = self.const_u32(32);
        let warp_base = self.result_op(OP_I_MUL, u32_ty, &[warp, thirty_two]);
        let slot32 = self.result_op(OP_I_ADD, u32_ty, &[warp_base, lane]);
        let i64_ty = self.i64_ty;
        let slot = self.result_op(OP_U_CONVERT, i64_ty, &[slot32]);
        let bool_ty = self.bool_ty;
        let active = self.result_op(OP_S_LESS_THAN, bool_ty, &[slot, count]);
        let mask = self.ballot_mask(active);
        let shifted_mask = self.emit_u32_shift(OP_SHIFT_RIGHT_LOGICAL, mask, lane);
        let one = self.const_u32(1);
        let bit = self.result_op(OP_BITWISE_AND, u32_ty, &[shifted_mask, one]);
        let zero32 = self.const_u32(0);
        let active_mask = self.result_op(OP_I_NOT_EQUAL, bool_ty, &[bit, zero32]);
        let zero64 = self.const_i64(0);
        let mut acc = self.result_op(OP_SELECT, i64_ty, &[active_mask, slot, zero64]);
        for delta in [16_u32, 8, 4, 2, 1] {
            let other = self.shuffle_down(acc, i64_ty, delta);
            acc = self.result_op(OP_I_ADD, i64_ty, &[acc, other]);
        }
        self.store_var(result, acc)
    }
}
