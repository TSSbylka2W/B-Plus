use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{Cond, Mem, Reg, VectorOp, Xmm};
use bpc_mir::{MirBlock, MirInstr, MirVReg};
use bpc_parser::ast::BinaryOp;

impl Emitter<'_> {
    pub(super) fn emit_vector_binary(&mut self, instr: &MirInstr) -> Result<(), BackendError> {
        let MirInstr::VectorBinary {
            dest,
            op,
            left,
            right,
            ty,
        } = instr
        else {
            return Err(BackendError::new("vector instruction expected"));
        };
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(BackendError::new("vector operation on non-vector type"));
        };
        let vector_op = if element.is_float() {
            float_vector_op(*op)?
        } else {
            vector_op(*op).ok_or_else(|| BackendError::new("unsupported vector operator"))?
        };
        let element_bytes =
            u8::try_from(element.size()).map_err(|_| BackendError::new("vector width"))?;
        let total = u64::from(lanes)
            .checked_mul(element.size())
            .ok_or_else(|| BackendError::new("vector size overflow"))?;
        match total {
            16 => {
                self.clear_vec_cache();
                self.emit_vector_sse(*dest, vector_op, *left, *right, element_bytes, false)
            }
            32 if self.vec_avx => {
                self.emit_vector_avx(*dest, vector_op, *left, *right, element_bytes)
            }
            32 => {
                self.clear_vec_cache();
                self.emit_vector_sse(*dest, vector_op, *left, *right, element_bytes, true)
            }
            _ => {
                self.clear_vec_cache();
                self.emit_vector_binary_scalar(*dest, *op, *left, *right, ty)
            }
        }
    }

    fn emit_vector_avx(
        &mut self,
        dest: MirVReg,
        op: VectorOp,
        left: MirVReg,
        right: MirVReg,
        element_bytes: u8,
    ) -> Result<(), BackendError> {
        let dest_disp = self.vec_slot_disp(dest);
        let left_reg = self
            .vec_slot_disp(left)
            .and_then(|disp| self.cached_vec(disp));
        let right_reg = self
            .vec_slot_disp(right)
            .and_then(|disp| self.cached_vec(disp));
        let target = self.alloc_vec_reg(dest_disp, left_reg, right_reg);
        let first = if let Some(reg) = left_reg {
            reg
        } else {
            let mem = self.vector_mem(left)?;
            self.asm.avx_movdqu_load(target, mem);
            target
        };
        if let Some(reg) = right_reg {
            self.asm
                .avx_vector_reg(op, element_bytes, target, first, reg);
        } else {
            let mem = self.vector_mem(right)?;
            self.asm
                .avx_vector_mem(op, element_bytes, target, first, mem);
        }
        let dest_mem = self.vector_mem(dest)?;
        self.asm.avx_movdqu_store(dest_mem, target);
        if let Some(disp) = dest_disp {
            self.vec_cache.push((disp, target));
        } else {
            self.clear_vec_cache();
        }
        Ok(())
    }

    fn emit_vector_sse(
        &mut self,
        dest: MirVReg,
        op: VectorOp,
        left: MirVReg,
        right: MirVReg,
        element_bytes: u8,
        wide: bool,
    ) -> Result<(), BackendError> {
        self.load_into(dest, Reg::R10)?;
        self.load_into(left, Reg::R11)?;
        self.asm.movdqu_xmm_mem(Xmm::X0, Mem::new(Reg::R11, 0));
        if wide {
            self.asm.movdqu_xmm_mem(Xmm::X2, Mem::new(Reg::R11, 16));
        }
        self.load_into(right, Reg::R11)?;
        self.asm.movdqu_xmm_mem(Xmm::X1, Mem::new(Reg::R11, 0));
        self.asm.vector_sse_reg(op, element_bytes, Xmm::X0, Xmm::X1);
        if wide {
            self.asm.movdqu_xmm_mem(Xmm::X1, Mem::new(Reg::R11, 16));
            self.asm.vector_sse_reg(op, element_bytes, Xmm::X2, Xmm::X1);
        }
        self.asm.movdqu_mem_xmm(Mem::new(Reg::R10, 0), Xmm::X0);
        if wide {
            self.asm.movdqu_mem_xmm(Mem::new(Reg::R10, 16), Xmm::X2);
        }
        Ok(())
    }
    pub(super) fn emit_vector_block(
        &mut self,
        index: usize,
        block: &MirBlock,
        plan: Option<crate::emit_opt::BranchPlan>,
        func_skips: &[bool],
        nonneg: &[Vec<Vec<bool>>],
    ) -> Result<(), BackendError> {
        let avx = self.asm.label();
        let join = self.asm.label();
        let features = self.layout.cpu_features();
        self.asm.mov_reg_mem(Reg::R10, Mem::rip(features, 0));
        self.asm.test(Reg::R10, Reg::R10);
        self.asm.jump_if(Cond::NotEqual, avx);
        self.reset_vectors(false);
        self.emit_block_body(index, block, plan, func_skips, nonneg)?;
        self.asm.jump(join);
        self.asm.bind(avx);
        self.consts.fill(None);
        self.func_targets.fill(None);
        self.reset_addrs();
        self.reset_vectors(true);
        self.emit_block_body(index, block, plan, func_skips, nonneg)?;
        self.asm.vzeroupper();
        self.asm.bind(join);
        self.reset_vectors(false);
        Ok(())
    }

    pub(super) fn emit_block_body(
        &mut self,
        index: usize,
        block: &MirBlock,
        plan: Option<crate::emit_opt::BranchPlan>,
        func_skips: &[bool],
        nonneg_rows: &[Vec<Vec<bool>>],
    ) -> Result<(), BackendError> {
        for (position, instr) in block.instrs.iter().enumerate() {
            self.nonneg = nonneg_rows
                .get(index)
                .and_then(|row| row.get(position))
                .cloned()
                .unwrap_or_default();
            self.ranges = self
                .range_rows
                .get(index)
                .and_then(|row| row.get(position))
                .cloned()
                .unwrap_or_default();
            if plan.is_some_and(|value| value.instr == position) {
                continue;
            }
            if func_skips.get(position).copied().unwrap_or(false)
                && let MirInstr::FuncAddr { dest, function } = instr
            {
                self.set_func_target(*dest, Some(*function));
                continue;
            }
            if let MirInstr::Const { dest, .. } = instr
                && self
                    .static_consts
                    .get(dest.index())
                    .copied()
                    .flatten()
                    .is_some()
            {
                continue;
            }
            self.emit_instr(instr)?;
        }
        Ok(())
    }
}

pub fn block_has_wide_vector(block: &bpc_mir::MirBlock) -> bool {
    block.instrs.iter().any(|instr| match instr {
        MirInstr::VectorBinary { ty, .. }
        | MirInstr::VectorUnary { ty, .. }
        | MirInstr::VectorCompare { ty, .. }
        | MirInstr::VectorSimd { ty, .. } => ty.vector_parts().is_some_and(|(element, lanes)| {
            u64::from(lanes)
                .checked_mul(element.size())
                .is_some_and(|bytes| bytes == 32)
        }),
        MirInstr::ScanEq { ty, .. } | MirInstr::ShuffleLut { ty, .. } => {
            ty.fixed_bytes() == Some(32)
        }
        MirInstr::MemCopy { bytes, .. } => *bytes >= 32,
        _ => false,
    })
}

fn vector_op(op: BinaryOp) -> Option<VectorOp> {
    match op {
        BinaryOp::Add => Some(VectorOp::Add),
        BinaryOp::Subtract => Some(VectorOp::Subtract),
        BinaryOp::BitXor => Some(VectorOp::Xor),
        BinaryOp::BitAnd => Some(VectorOp::And),
        BinaryOp::BitOr => Some(VectorOp::Or),
        _ => None,
    }
}

fn float_vector_op(op: BinaryOp) -> Result<VectorOp, BackendError> {
    match op {
        BinaryOp::Add => Ok(VectorOp::FloatAdd),
        BinaryOp::Subtract => Ok(VectorOp::FloatSubtract),
        BinaryOp::Multiply => Ok(VectorOp::FloatMultiply),
        BinaryOp::Divide => Ok(VectorOp::FloatDivide),
        _ => Err(BackendError::new("unsupported vector operator")),
    }
}
