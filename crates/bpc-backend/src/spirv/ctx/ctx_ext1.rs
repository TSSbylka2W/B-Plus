use super::{
    Addr, BackendError, FuncCtx, OP_BITCAST, OP_I_ADD, OP_LOAD, OP_S_CONVERT,
    OP_SHIFT_RIGHT_LOGICAL, OP_STORE, OP_U_CONVERT, Ty, Val, spv_ty,
};
impl FuncCtx<'_> {
    pub fn vreg_ty(&self, index: u32) -> Result<Ty, BackendError> {
        let idx = usize::try_from(index).unwrap_or(usize::MAX);
        self.function
            .vregs
            .get(idx)
            .map(|info| info.ty.clone())
            .ok_or_else(|| BackendError::new(format!("missing MIR vreg %{index}")))
    }

    pub fn result_op(&mut self, opcode: u32, ty: u32, operands: &[u32]) -> u32 {
        let id = self.em.id();
        let mut words = Vec::with_capacity(operands.len() + 2);
        words.push(ty);
        words.push(id);
        words.extend_from_slice(operands);
        self.em.fn_inst(opcode, &words);
        id
    }

    pub fn load_var(&mut self, index: u32) -> Result<Val, BackendError> {
        let Some(var) = self.vars.get(&index) else {
            return Err(BackendError::new(format!(
                "MIR vreg %{index} has no SPIR-V variable"
            )));
        };
        let (ptr, ty) = (var.var, var.ty);
        let id = self.result_op(OP_LOAD, ty, &[ptr]);
        Ok(Val { id, ty })
    }

    pub fn store_var(&mut self, index: u32, value: u32) -> Result<(), BackendError> {
        let Some(var) = self.vars.get(&index) else {
            return Err(BackendError::new(format!(
                "MIR vreg %{index} has no SPIR-V variable"
            )));
        };
        self.em.fn_inst(OP_STORE, &[var.var, value]);
        Ok(())
    }

    pub fn has_var(&self, index: u32) -> bool {
        self.vars.contains_key(&index)
    }

    pub fn addr_of(&self, index: u32) -> Result<Addr, BackendError> {
        self.addr
            .get(&index)
            .cloned()
            .ok_or_else(|| BackendError::new(format!("MIR vreg %{index} is not an address")))
    }

    pub fn value_ty(&mut self, ty: &Ty) -> Result<u32, BackendError> {
        spv_ty(self.tt, self.em, ty)
    }

    pub fn const_i64(&mut self, value: i64) -> u32 {
        let ty = self.i64_ty;
        let bits = u64::from_ne_bytes(value.to_ne_bytes());
        self.tt.const_int(self.em, ty, 64, bits)
    }

    pub fn const_u32(&mut self, value: u32) -> u32 {
        self.tt.const_u32(self.em, value)
    }

    pub fn const_f32(&mut self, value: f32) -> u32 {
        self.tt.const_f32(self.em, value.to_bits())
    }

    pub fn emit_add_i64(&mut self, left: u32, right: u32) -> u32 {
        let ty = self.i64_ty;
        self.result_op(OP_I_ADD, ty, &[left, right])
    }

    pub fn add_const_bytes(&mut self, base: Option<u32>, delta: i64) -> Option<u32> {
        if delta == 0 && base.is_none() {
            return None;
        }
        let constant = self.const_i64(delta);
        base.map_or(Some(constant), |id| Some(self.emit_add_i64(id, constant)))
    }

    pub fn to_i64(&mut self, value: &Val, mir: &Ty) -> Result<u32, BackendError> {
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
        let opcode = if kind.is_signed() {
            OP_S_CONVERT
        } else {
            OP_U_CONVERT
        };
        Ok(self.result_op(opcode, target, &[value.id]))
    }

    pub fn load_i64_value(&mut self, vreg: u32) -> Result<u32, BackendError> {
        let mir = self.vreg_ty(vreg)?;
        let value = self.load_var(vreg)?;
        self.to_i64(&value, &mir)
    }

    pub fn bitcast_same(&mut self, value: u32, from_ty: u32, to_ty: u32) -> u32 {
        if from_ty == to_ty {
            return value;
        }
        self.result_op(OP_BITCAST, to_ty, &[value])
    }

    pub fn log2_exact(value: u32) -> Result<u32, BackendError> {
        if value == 0 || !value.is_power_of_two() {
            return Err(BackendError::new(
                "SPIR-V byte stride must be a power of two",
            ));
        }
        Ok(value.trailing_zeros())
    }

    pub fn shift_right_bytes(&mut self, offset: u32, stride: u32) -> Result<u32, BackendError> {
        let shift = Self::log2_exact(stride)?;
        if shift == 0 {
            return Ok(offset);
        }
        let ty = self.i64_ty;
        let amount = self.const_i64(i64::from(shift));
        Ok(self.result_op(OP_SHIFT_RIGHT_LOGICAL, ty, &[offset, amount]))
    }
}
