use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{Mem, Reg, Xmm};
use bpc_mir::{MirInstr, MirVReg};
use bpc_typecheck::Ty;

const CACHE_REGS: [Xmm; 4] = [Xmm::X0, Xmm::X1, Xmm::X2, Xmm::X3];

impl Emitter<'_> {
    pub(super) fn reset_vectors(&mut self, avx: bool) {
        self.vec_avx = avx;
        self.vec_cache.clear();
    }

    pub(super) fn clear_vec_cache(&mut self) {
        self.vec_cache.clear();
    }

    pub(super) fn vec_clobbers(&self, instr: &MirInstr) -> bool {
        match instr {
            MirInstr::Call { .. }
            | MirInstr::Store { .. }
            | MirInstr::StoreBe { .. }
            | MirInstr::Zero { .. }
            | MirInstr::Opaque { .. }
            | MirInstr::ReadEvent { .. }
            | MirInstr::VectorUnary { .. }
            | MirInstr::VectorCompare { .. }
            | MirInstr::VectorSimd { .. }
            | MirInstr::ScanEq { .. }
            | MirInstr::ShuffleLut { .. } => true,
            MirInstr::Load { ty, .. } => matches!(ty, Ty::F32),
            MirInstr::Binary { left, .. } => {
                matches!(self.vreg_ty(*left), Ty::F32 | Ty::F64)
            }
            MirInstr::Cast {
                operand, target, ..
            } => {
                matches!(self.vreg_ty(*operand), Ty::F32 | Ty::F64)
                    || matches!(target, Ty::F32 | Ty::F64)
            }
            _ => false,
        }
    }

    pub(super) fn vec_slot_disp(&self, reg: MirVReg) -> Option<i32> {
        let desc = self.desc_of(reg)?;
        if desc.index.is_some() {
            return None;
        }
        let crate::emit_addr::DescBase::Slot(disp) = desc.base else {
            return None;
        };
        disp.checked_add(desc.disp)
    }

    pub(super) fn cached_vec(&self, disp: i32) -> Option<Xmm> {
        self.vec_cache
            .iter()
            .rev()
            .find(|(entry, _)| *entry == disp)
            .map(|(_, reg)| *reg)
    }

    pub(super) fn alloc_vec_reg(
        &mut self,
        dest_disp: Option<i32>,
        left: Option<Xmm>,
        right: Option<Xmm>,
    ) -> Xmm {
        if let Some(disp) = dest_disp
            && let Some(reg) = self.cached_vec(disp)
            && (left.is_some() || right != Some(reg))
        {
            self.vec_cache.retain(|(entry, _)| *entry != disp);
            return reg;
        }
        if let Some(disp) = dest_disp {
            self.vec_cache.retain(|(entry, _)| *entry != disp);
        }
        for reg in CACHE_REGS {
            let used = self.vec_cache.iter().any(|(_, entry)| *entry == reg);
            if !used && Some(reg) != left && Some(reg) != right {
                return reg;
            }
        }
        if let Some(position) = self
            .vec_cache
            .iter()
            .position(|(_, reg)| Some(*reg) != left && Some(*reg) != right)
        {
            return self.vec_cache.remove(position).1;
        }
        CACHE_REGS[0]
    }

    pub(super) fn vector_mem(&mut self, reg: MirVReg) -> Result<Mem, BackendError> {
        if let Some(desc) = self.desc_of(reg) {
            return self.materialize_mem(desc);
        }
        if let Some(direct) = self.alloc_regs.get(reg.index()).copied().flatten() {
            return Ok(Mem::new(direct, 0));
        }
        self.load_into(reg, Reg::R11)?;
        Ok(Mem::new(Reg::R11, 0))
    }
}
