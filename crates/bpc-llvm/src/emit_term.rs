use crate::emit_fn::FnEmitter;
use crate::error::LlvmError;
use crate::support::{DOUBLE, I64, PTR, VOID};
use bpc_mir::{MirBlockId, MirInstr, MirTerminator, MirVReg};

impl FnEmitter<'_> {
    pub fn emit_terminator(
        &mut self,
        block_index: usize,
        terminator: Option<&MirTerminator>,
    ) -> Result<(), LlvmError> {
        let Some(terminator) = terminator else {
            return Err(LlvmError::new("MIR block has no terminator"));
        };
        match terminator {
            MirTerminator::Goto(target) => {
                self.check_block(*target)?;
                if target.index() <= block_index {
                    let mask = self.loop_protection_mask(target.index(), block_index);
                    let metadata = self.module.loop_metadata_for(mask);
                    self.push(format!(
                        "  br label %b{}, !llvm.loop !{}",
                        target.index(),
                        metadata
                    ));
                } else {
                    self.push(format!("  br label %b{}", target.index()));
                }
            }
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.check_block(*then_block)?;
                self.check_block(*else_block)?;
                if let Some(taken) = self.branch_outcome(*condition) {
                    let target = if taken { *then_block } else { *else_block };
                    self.push(format!("  br label %b{}", target.index()));
                    return Ok(());
                }
                let flag = self.bool_flag(*condition);
                let function_name = self.function.name.clone();
                let weights = crate::profile_emit::branch_weights(
                    self.module,
                    &function_name,
                    then_block.index(),
                    else_block.index(),
                );
                self.push(format!(
                    "  br i1 {flag}, label %b{}, label %b{}{weights}",
                    then_block.index(),
                    else_block.index()
                ));
            }
            MirTerminator::Return(value) => self.emit_return(*value),
            MirTerminator::Unreachable => self.push("  unreachable".to_owned()),
        }
        Ok(())
    }

    fn loop_protection_mask(&self, header: usize, tail: usize) -> u8 {
        let global = crate::context::loop_protection();
        if global == 0 {
            return 0;
        }
        let mut vectorized = false;
        for index in header..=tail {
            let Some(block) = self.function.blocks.get(index) else {
                continue;
            };
            for instr in &block.instrs {
                if matches!(
                    instr,
                    MirInstr::VectorBinary { .. }
                        | MirInstr::VectorCompare { .. }
                        | MirInstr::VectorUnary { .. }
                        | MirInstr::VectorSimd { .. }
                        | MirInstr::ScanEq { .. }
                        | MirInstr::ShuffleLut { .. }
                ) {
                    vectorized = true;
                    break;
                }
            }
            if vectorized {
                break;
            }
        }
        if vectorized {
            global
        } else {
            0
        }
    }

    fn check_block(&self, block: MirBlockId) -> Result<(), LlvmError> {
        if block.index() >= self.function.blocks.len() {
            return Err(LlvmError::new("branch to unknown MIR block"));
        }
        Ok(())
    }

    fn branch_outcome(&self, condition: MirVReg) -> Option<bool> {
        if let Some(bits) = self
            .analysis
            .const_int
            .get(condition.index())
            .copied()
            .flatten()
        {
            return Some(bits != 0);
        }
        let range = self
            .analysis
            .single_range
            .get(condition.index())
            .copied()
            .flatten()?;
        if range.lo > 0 || range.hi < 0 {
            return Some(true);
        }
        if range.lo == 0 && range.hi == 0 {
            return Some(false);
        }
        None
    }

    fn emit_return(&mut self, value: Option<MirVReg>) {
        let return_type = self.sig.ret;
        if return_type == VOID {
            self.push("  ret void".to_owned());
            return;
        }
        if let Some(value) = value {
            let raw = self.load_reg(value);
            let source = self.vtype(value);
            let converted = self.coerce(raw, source, return_type);
            self.push(format!("  ret {return_type} {converted}"));
            return;
        }
        let zero = if return_type == DOUBLE {
            "0.000000e+00"
        } else if return_type == PTR {
            "null"
        } else {
            "0"
        };
        let zero = if return_type == I64 || return_type == PTR || return_type == DOUBLE {
            zero.to_owned()
        } else {
            "0".to_owned()
        };
        self.push(format!("  ret {return_type} {zero}"));
    }
}
