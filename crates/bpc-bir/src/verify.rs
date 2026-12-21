use crate::error::BirError;
use crate::ids::{BlockId, RegId};
use crate::ir::{BirBlock, BirFunction, BirInstr, BirProgram, BirTerminator, Place, Projection};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};

pub fn verify_program(program: &BirProgram, file: &str) -> Result<(), BirError> {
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
        Err(BirError::new(verifier.errors))
    }
}

struct Verifier<'a> {
    file: &'a str,
    errors: Vec<Diagnostic>,
}

impl Verifier<'_> {
    fn verify_function(&mut self, function: &BirFunction) {
        let block_count = function.blocks.len();
        let reg_count = function.regs.len();
        let entry = function.entry.index();
        if entry >= block_count {
            self.error(
                "E0602",
                format!("function `{}` entry block is out of range", function.name),
                ByteSpan::saturating_new(0, 0),
            );
        }
        for param in &function.params {
            if param.index() >= reg_count {
                self.error(
                    "E0602",
                    format!(
                        "function `{}` has an out-of-range parameter register",
                        function.name
                    ),
                    ByteSpan::saturating_new(0, 0),
                );
            }
        }
        for (index, block) in function.blocks.iter().enumerate() {
            self.verify_block(function, index, block, block_count, reg_count);
        }
    }

    fn verify_block(
        &mut self,
        function: &BirFunction,
        index: usize,
        block: &BirBlock,
        block_count: usize,
        reg_count: usize,
    ) {
        let span = ByteSpan::saturating_new(0, 0);
        for instr in &block.instrs {
            self.verify_instr(function, index, instr, reg_count);
        }
        let Some(terminator) = &block.terminator else {
            self.error(
                "E0601",
                format!(
                    "block {index} in function `{}` has no terminator",
                    function.name
                ),
                span,
            );
            return;
        };
        match terminator {
            BirTerminator::Goto(target) => {
                self.check_block(function, index, *target, block_count);
            }
            BirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.check_reg(function, index, *condition, reg_count);
                self.check_block(function, index, *then_block, block_count);
                self.check_block(function, index, *else_block, block_count);
            }
            BirTerminator::Return(value) => {
                if let Some(value) = value {
                    self.check_reg(function, index, *value, reg_count);
                }
            }
            BirTerminator::Unreachable => {}
        }
    }

    fn verify_instr(
        &mut self,
        function: &BirFunction,
        block: usize,
        instr: &BirInstr,
        reg_count: usize,
    ) {
        match instr {
            BirInstr::Const { dest, .. }
            | BirInstr::FunctionRef { dest, .. }
            | BirInstr::Opaque { dest, .. }
            | BirInstr::ReadEvent { dest, .. }
            | BirInstr::LoadGlobal { dest, .. } => {
                self.check_reg(function, block, *dest, reg_count);
            }
            BirInstr::EnumVariant { dest, fields, .. } => {
                self.check_reg(function, block, *dest, reg_count);
                for field in fields {
                    self.check_reg(function, block, *field, reg_count);
                }
            }
            BirInstr::Copy { dest, source } => {
                self.check_reg(function, block, *dest, reg_count);
                self.check_reg(function, block, *source, reg_count);
            }
            BirInstr::Binary {
                dest, left, right, ..
            }
            | BirInstr::AssignOp {
                dest, left, right, ..
            } => {
                self.check_reg(function, block, *dest, reg_count);
                self.check_reg(function, block, *left, reg_count);
                self.check_reg(function, block, *right, reg_count);
            }
            BirInstr::Unary { dest, operand, .. }
            | BirInstr::Cast { dest, operand, .. }
            | BirInstr::EnumTag {
                dest,
                value: operand,
            } => {
                self.check_reg(function, block, *dest, reg_count);
                self.check_reg(function, block, *operand, reg_count);
            }
            BirInstr::Call { dest, callee, args } => {
                self.check_reg(function, block, *dest, reg_count);
                self.check_reg(function, block, *callee, reg_count);
                for arg in args {
                    self.check_reg(function, block, *arg, reg_count);
                }
            }
            BirInstr::Array { dest, elements } => {
                self.check_reg(function, block, *dest, reg_count);
                for element in elements {
                    self.check_reg(function, block, *element, reg_count);
                }
            }
            BirInstr::ArrayRepeat {
                dest,
                element,
                count,
            } => {
                self.check_reg(function, block, *dest, reg_count);
                self.check_reg(function, block, *element, reg_count);
                let _ = count;
            }
            BirInstr::Struct { dest, fields, .. } => {
                self.check_reg(function, block, *dest, reg_count);
                for (_, value) in fields {
                    self.check_reg(function, block, *value, reg_count);
                }
            }
            BirInstr::Slice { dest, place, .. }
            | BirInstr::Load { dest, place }
            | BirInstr::AddressOf { dest, place } => {
                self.check_reg(function, block, *dest, reg_count);
                self.check_place(function, block, place, reg_count);
            }
            BirInstr::Store { place, value } => {
                self.check_place(function, block, place, reg_count);
                self.check_reg(function, block, *value, reg_count);
            }
            BirInstr::StoreGlobal { value, .. } => {
                self.check_reg(function, block, *value, reg_count);
            }
        }
    }

    fn check_place(
        &mut self,
        function: &BirFunction,
        block: usize,
        place: &Place,
        reg_count: usize,
    ) {
        if let crate::ir::PlaceRoot::Reg(reg) | crate::ir::PlaceRoot::Deref(reg) = place.root {
            self.check_reg(function, block, reg, reg_count);
        }
        for projection in &place.path {
            if let Projection::Index { index, .. } = projection {
                self.check_reg(function, block, *index, reg_count);
            }
        }
    }

    fn check_reg(&mut self, function: &BirFunction, block: usize, reg: RegId, reg_count: usize) {
        if reg.index() >= reg_count {
            self.error(
                "E0602",
                format!(
                    "block {block} in function `{}` uses out-of-range register {}",
                    function.name,
                    reg.index()
                ),
                ByteSpan::saturating_new(0, 0),
            );
        }
    }

    fn check_block(
        &mut self,
        function: &BirFunction,
        block: usize,
        target: BlockId,
        block_count: usize,
    ) {
        if target.index() >= block_count {
            self.error(
                "E0602",
                format!(
                    "block {block} in function `{}` branches to missing block {}",
                    function.name,
                    target.index()
                ),
                ByteSpan::saturating_new(0, 0),
            );
        }
    }

    fn error(&mut self, code: &str, message: String, span: ByteSpan) {
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Bir, message);
        if let Ok(diagnostic) = created {
            self.errors
                .push(diagnostic.with_file(self.file.to_owned()).with_span(span));
        }
    }
}
