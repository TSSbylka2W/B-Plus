use crate::error::MirError;
use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirFunction, MirInstr, MirProgram, MirTerminator};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};

pub fn verify_program(program: &MirProgram, file: &str) -> Result<(), MirError> {
    let mut verifier = Verifier {
        file,
        errors: Vec::new(),
    };
    for function in &program.functions {
        verifier.verify_function(function);
    }
    if verifier.errors.is_empty() {
        Ok(())
    } else {
        Err(MirError::new(verifier.errors))
    }
}

#[cfg(debug_assertions)]
pub fn verify_one(function: &MirFunction) -> bool {
    let mut verifier = Verifier {
        file: "optimized",
        errors: Vec::new(),
    };
    verifier.verify_function(function);
    verifier.errors.is_empty()
}

struct Verifier<'a> {
    file: &'a str,
    errors: Vec<Diagnostic>,
}

impl Verifier<'_> {
    fn verify_function(&mut self, function: &MirFunction) {
        let block_count = function.blocks.len();
        let vreg_count = function.vregs.len();
        let slot_count = function.slots.len();
        if function.entry.index() >= block_count {
            self.error(
                "E0702",
                format!("function `{}` entry block is out of range", function.name),
            );
        }
        for vreg in function.params.iter().chain(function.sret.iter()) {
            self.check_vreg(function, *vreg, vreg_count);
        }
        for (index, block) in function.blocks.iter().enumerate() {
            self.verify_block(function, index, block, block_count, vreg_count, slot_count);
        }
    }

    fn verify_block(
        &mut self,
        function: &MirFunction,
        index: usize,
        block: &MirBlock,
        block_count: usize,
        vreg_count: usize,
        slot_count: usize,
    ) {
        for instr in &block.instrs {
            self.verify_instr(function, instr, vreg_count, slot_count);
        }
        let Some(terminator) = &block.terminator else {
            self.error(
                "E0701",
                format!("block {index} in `{}` has no terminator", function.name),
            );
            return;
        };
        match terminator {
            MirTerminator::Goto(target) => {
                self.check_block(function, index, *target, block_count);
            }
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.check_vreg(function, *condition, vreg_count);
                self.check_block(function, index, *then_block, block_count);
                self.check_block(function, index, *else_block, block_count);
            }
            MirTerminator::Return(value) => {
                if let Some(value) = value {
                    self.check_vreg(function, *value, vreg_count);
                }
            }
            MirTerminator::Unreachable => {}
        }
    }

    fn verify_instr(
        &mut self,
        function: &MirFunction,
        instr: &MirInstr,
        vreg_count: usize,
        slot_count: usize,
    ) {
        match instr {
            MirInstr::Const { dest, .. }
            | MirInstr::FuncAddr { dest, .. }
            | MirInstr::Opaque { dest, .. }
            | MirInstr::ReadEvent { dest, .. }
            | MirInstr::GlobalAddr { dest, .. } => {
                self.check_vreg(function, *dest, vreg_count);
            }
            MirInstr::Copy { dest, source } | MirInstr::MemCopy { dest, source, .. } => {
                self.check_vreg(function, *dest, vreg_count);
                self.check_vreg(function, *source, vreg_count);
            }
            MirInstr::Binary {
                dest, left, right, ..
            }
            | MirInstr::VectorBinary {
                dest, left, right, ..
            }
            | MirInstr::VectorCompare {
                dest, left, right, ..
            } => {
                self.check_vreg(function, *dest, vreg_count);
                self.check_vreg(function, *left, vreg_count);
                self.check_vreg(function, *right, vreg_count);
            }
            MirInstr::VectorUnary { dest, operand, .. }
            | MirInstr::Unary { dest, operand, .. }
            | MirInstr::Cast { dest, operand, .. } => {
                self.check_vreg(function, *dest, vreg_count);
                self.check_vreg(function, *operand, vreg_count);
            }
            MirInstr::Call {
                dest,
                callee,
                args,
                sret,
            } => {
                if let Some(dest) = dest {
                    self.check_vreg(function, *dest, vreg_count);
                }
                if let Some(sret) = sret {
                    self.check_vreg(function, *sret, vreg_count);
                }
                self.check_vreg(function, *callee, vreg_count);
                for arg in args {
                    self.check_vreg(function, *arg, vreg_count);
                }
            }
            MirInstr::SlotAddr { dest, slot } => {
                self.check_vreg(function, *dest, vreg_count);
                if slot.index() >= slot_count {
                    self.error(
                        "E0702",
                        format!("function `{}` uses out-of-range slot", function.name),
                    );
                }
            }
            MirInstr::Load { dest, address, .. } | MirInstr::LoadBe { dest, address, .. } => {
                self.check_vreg(function, *dest, vreg_count);
                self.check_vreg(function, *address, vreg_count);
            }
            MirInstr::Offset { dest, base, .. } => {
                self.check_vreg(function, *dest, vreg_count);
                self.check_vreg(function, *base, vreg_count);
            }
            MirInstr::Index {
                dest, base, index, ..
            } => {
                self.check_vreg(function, *dest, vreg_count);
                self.check_vreg(function, *base, vreg_count);
                self.check_vreg(function, *index, vreg_count);
            }
            other => self.verify_instr_tail(function, other, vreg_count),
        }
    }

    fn verify_instr_tail(&mut self, function: &MirFunction, instr: &MirInstr, vreg_count: usize) {
        match instr {
            MirInstr::Store { address, value, .. } | MirInstr::StoreBe { address, value, .. } => {
                self.check_vreg(function, *address, vreg_count);
                self.check_vreg(function, *value, vreg_count);
            }
            MirInstr::Zero { address, .. } => {
                self.check_vreg(function, *address, vreg_count);
            }
            MirInstr::BoundsCheck { index, length } => {
                self.check_vreg(function, *index, vreg_count);
                self.check_vreg(function, *length, vreg_count);
            }
            MirInstr::Prefetch { address, locality } => {
                self.check_vreg(function, *address, vreg_count);
                if !(1..=3).contains(locality) {
                    self.error(
                        "E0702",
                        format!(
                            "function `{}` uses prefetch locality {} outside 1..=3",
                            function.name, locality
                        ),
                    );
                }
            }
            MirInstr::Select {
                dest,
                condition,
                then_value,
                else_value,
            } => {
                self.check_vreg(function, *dest, vreg_count);
                self.check_vreg(function, *condition, vreg_count);
                self.check_vreg(function, *then_value, vreg_count);
                self.check_vreg(function, *else_value, vreg_count);
            }
            MirInstr::ShuffleLut {
                dest,
                data,
                table,
                ty,
            } => {
                self.check_vreg(function, *dest, vreg_count);
                self.check_vreg(function, *data, vreg_count);
                self.check_vreg(function, *table, vreg_count);
                if !matches!(ty.fixed_bytes(), Some(16 | 32)) {
                    self.error(
                        "E0702",
                        format!(
                            "function `{}` uses shuffle_lut with invalid width",
                            function.name
                        ),
                    );
                }
            }
            MirInstr::ScanEq {
                dest,
                source,
                byte,
                ty,
            } => {
                self.check_vreg(function, *dest, vreg_count);
                self.check_vreg(function, *source, vreg_count);
                self.check_vreg(function, *byte, vreg_count);
                if !matches!(ty.fixed_bytes(), Some(16 | 32)) {
                    self.error(
                        "E0702",
                        format!(
                            "function `{}` uses scan_eq with invalid width",
                            function.name
                        ),
                    );
                }
            }
            _ => {}
        }
    }

    fn check_vreg(&mut self, function: &MirFunction, reg: MirVReg, count: usize) {
        if reg.index() >= count {
            self.error(
                "E0702",
                format!(
                    "function `{}` uses out-of-range vreg {}",
                    function.name,
                    reg.index()
                ),
            );
        }
    }

    fn check_block(
        &mut self,
        function: &MirFunction,
        block: usize,
        target: MirBlockId,
        count: usize,
    ) {
        if target.index() >= count {
            self.error(
                "E0702",
                format!(
                    "block {block} in `{}` targets missing block {}",
                    function.name,
                    target.index()
                ),
            );
        }
    }

    fn error(&mut self, code: &str, message: String) {
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Mir, message);
        if let Ok(diagnostic) = created {
            self.errors.push(
                diagnostic
                    .with_file(self.file.to_owned())
                    .with_span(ByteSpan::saturating_new(0, 0)),
            );
        }
    }
}
