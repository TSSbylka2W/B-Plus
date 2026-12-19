use crate::emit::Emitter;
use crate::emit_addr::{AddrDesc, DescBase};
use crate::error::BackendError;
use crate::x64::{AluOp, Mem, Reg};
use bpc_mir::MirVReg;

impl Emitter<'_> {
    fn add_disp(&mut self, reg: Reg, disp: i32) {
        if disp == 0 {
            return;
        }
        self.asm.alu_imm32(AluOp::Add, reg, disp);
    }

    pub(super) fn materialize_desc(
        &mut self,
        desc: AddrDesc,
        target: Reg,
    ) -> Result<(), BackendError> {
        let temp = if target == Reg::R11 {
            Reg::Rcx
        } else {
            Reg::R11
        };
        match desc.base {
            DescBase::Slot(disp) => {
                let total = i64::from(disp) + i64::from(desc.disp);
                let total =
                    i32::try_from(total).map_err(|_| BackendError::new("frame offset overflow"))?;
                self.asm.lea(target, Mem::new(Reg::Rbp, total));
            }
            DescBase::Global(label) => {
                self.asm.lea_rip(target, label);
            }
            DescBase::VReg(reg) => {
                self.load_into(reg, target)?;
            }
        }
        if let Some(index) = desc.index {
            self.load_into(index, temp)?;
            if desc.scale == 1 {
                self.asm.alu_reg(AluOp::Add, target, temp);
            } else {
                self.asm
                    .lea(target, Mem::with_scaled_index(target, temp, 0, desc.scale));
            }
        }
        if !matches!(desc.base, DescBase::Slot(_)) {
            self.add_disp(target, desc.disp);
        }
        Ok(())
    }

    pub(super) fn address_mem(&mut self, address: MirVReg) -> Result<Mem, BackendError> {
        let Some(desc) = self.desc_of(address) else {
            self.load(address)?;
            return Ok(Mem::new(Reg::Rax, 0));
        };
        self.materialize_mem(desc)
    }

    pub(super) fn materialize_mem(&mut self, desc: AddrDesc) -> Result<Mem, BackendError> {
        match desc.base {
            DescBase::Slot(disp) => {
                let total = i64::from(disp) + i64::from(desc.disp);
                let total =
                    i32::try_from(total).map_err(|_| BackendError::new("frame offset overflow"))?;
                if let Some(index) = desc.index {
                    self.load_into(index, Reg::R11)?;
                    Ok(Mem::with_scaled_index(
                        Reg::Rbp,
                        Reg::R11,
                        total,
                        desc.scale,
                    ))
                } else {
                    Ok(Mem::new(Reg::Rbp, total))
                }
            }
            DescBase::Global(label) => {
                if let Some(index) = desc.index {
                    self.asm.lea_rip(Reg::R10, label);
                    self.add_disp(Reg::R10, desc.disp);
                    self.load_into(index, Reg::R11)?;
                    Ok(Mem::with_scaled_index(Reg::R10, Reg::R11, 0, desc.scale))
                } else {
                    Ok(Mem::rip(label, desc.disp))
                }
            }
            DescBase::VReg(reg) => {
                self.load_into(reg, Reg::R10)?;
                if let Some(index) = desc.index {
                    self.load_into(index, Reg::R11)?;
                    Ok(Mem::with_scaled_index(
                        Reg::R10,
                        Reg::R11,
                        desc.disp,
                        desc.scale,
                    ))
                } else {
                    Ok(Mem::new(Reg::R10, desc.disp))
                }
            }
        }
    }
}
