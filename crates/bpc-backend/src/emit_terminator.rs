use crate::emit::Emitter;
use crate::error::BackendError;
use crate::x64::{Cond, Reg};
use bpc_mir::{MirBlock, MirTerminator};

impl Emitter<'_> {
    pub(super) fn terminator(
        &mut self,
        block: &MirBlock,
        labels: &[usize],
        epilogue: usize,
        plan: Option<crate::emit_opt::BranchPlan>,
        next_label: Option<usize>,
    ) -> Result<(), BackendError> {
        let Some(terminator) = &block.terminator else {
            return Err(BackendError::new("MIR block has no terminator"));
        };
        match terminator {
            MirTerminator::Goto(target) => {
                let target = crate::emit_util::block_label(labels, *target)?;
                if next_label != Some(target) {
                    self.asm.jump(target);
                }
            }
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let then_label = crate::emit_util::block_label(labels, *then_block)?;
                let else_label = crate::emit_util::block_label(labels, *else_block)?;
                if let Some(plan) = plan {
                    crate::emit_opt::emit_branch_plan(
                        self, plan, then_label, else_label, next_label,
                    )?;
                } else {
                    self.load(*condition)?;
                    self.asm.test(Reg::Rax, Reg::Rax);
                    if next_label == Some(then_label) {
                        self.asm.jump_if(Cond::Equal, else_label);
                    } else {
                        self.asm.jump_if(Cond::NotEqual, then_label);
                        if next_label != Some(else_label) {
                            self.asm.jump(else_label);
                        }
                    }
                }
            }
            MirTerminator::Return(value) => {
                if let Some(value) = value {
                    self.load(*value)?;
                } else {
                    self.asm.mov_imm64(Reg::Rax, 0);
                }
                self.asm.jump(epilogue);
            }
            MirTerminator::Unreachable => self.asm.ud2(),
        }
        Ok(())
    }
}
