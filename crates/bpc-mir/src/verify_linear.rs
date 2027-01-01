use crate::error::MirError;
use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirFunction, MirInstr, MirProgram, MirTerminator};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use std::collections::HashMap;
#[derive(Clone, Copy, Eq, PartialEq)]
enum Root {
    Slot(usize),
    Global(usize),
}
#[derive(Clone, Copy)]
struct Address {
    root: Root,
    offset: Option<i64>,
}
struct Linear<'a> {
    program: &'a MirProgram,
    file: &'a str,
    errors: Vec<Diagnostic>,
}
pub fn verify_linear(program: &MirProgram, file: &str) -> Result<(), MirError> {
    let mut checker = Linear {
        program,
        file,
        errors: Vec::new(),
    };
    checker.check_program();
    if checker.errors.is_empty() {
        Ok(())
    } else {
        Err(MirError::new(checker.errors))
    }
}
fn power_of_two(value: u32) -> bool {
    value > 0 && value.is_power_of_two()
}
fn access_width(instr: &MirInstr) -> Option<u64> {
    match instr {
        MirInstr::Load { ty, .. } | MirInstr::Store { ty, .. } => ty.fixed_bytes(),
        MirInstr::LoadBe { kind, .. } | MirInstr::StoreBe { kind, .. } => Some(kind.size()),
        MirInstr::Zero { bytes, .. } | MirInstr::MemCopy { bytes, .. } => Some(*bytes),
        _ => None,
    }
}
impl Linear<'_> {
    fn error(&mut self, code: &str, message: String) {
        if let Ok(diagnostic) = Diagnostic::try_new(code, Severity::Error, Stage::Mir, message) {
            let diagnostic = diagnostic
                .with_file(self.file.to_owned())
                .with_span(ByteSpan::saturating_new(0, 0));
            self.errors.push(diagnostic);
        }
    }
    fn check_program(&mut self) {
        for global in &self.program.globals {
            if global.bytes == 0 || !power_of_two(global.align) {
                let message = format!("global `{}` has invalid geometry", global.name);
                self.error("E0710", message);
            }
        }
        for function in &self.program.functions {
            self.check_function(function);
        }
    }
    fn check_function(&mut self, function: &MirFunction) {
        let name = function.name.clone();
        if function.entry.index() >= function.blocks.len() {
            self.error("E0711", format!("function `{name}` has invalid entry"));
        }
        for slot in &function.slots {
            let bad_align = !power_of_two(slot.align) || (slot.bytes >= 32 && slot.align < 64);
            if slot.bytes == 0 || bad_align {
                self.error("E0710", format!("function `{name}` has invalid slot"));
            }
        }
        let vregs = function.vregs.len();
        for reg in function.params.iter().copied().chain(function.sret) {
            if reg.index() >= vregs {
                self.error("E0712", format!("function `{name}` has invalid param"));
            }
        }
        for block in &function.blocks {
            self.check_block(function, block);
        }
    }
    fn check_block(&mut self, function: &MirFunction, block: &MirBlock) {
        let mut addresses = HashMap::new();
        for instr in &block.instrs {
            self.check_instr(function, instr, &mut addresses);
        }
        let name = function.name.clone();
        let Some(terminator) = &block.terminator else {
            self.error("E0711", format!("function `{name}` misses terminator"));
            return;
        };
        let blocks = function.blocks.len();
        match terminator {
            MirTerminator::Goto(target) => self.check_target(&name, *target, blocks),
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.check_reg(&name, *condition, function.vregs.len());
                self.check_target(&name, *then_block, blocks);
                self.check_target(&name, *else_block, blocks);
            }
            MirTerminator::Return(value) => {
                if let Some(value) = value {
                    self.check_reg(&name, *value, function.vregs.len());
                }
            }
            MirTerminator::Unreachable => {}
        }
    }
    fn check_target(&mut self, name: &str, target: MirBlockId, blocks: usize) {
        if target.index() >= blocks {
            self.error("E0711", format!("function `{name}` has invalid branch"));
        }
    }
    fn check_reg(&mut self, name: &str, reg: MirVReg, vregs: usize) {
        if reg.index() >= vregs {
            self.error("E0712", format!("function `{name}` uses invalid vreg"));
        }
    }
    fn check_instr(
        &mut self,
        function: &MirFunction,
        instr: &MirInstr,
        addresses: &mut HashMap<MirVReg, Address>,
    ) {
        let name = function.name.clone();
        let vregs = function.vregs.len();
        if let Some(dest) = crate::opt::defined_vreg(instr) {
            self.check_reg(&name, dest, vregs);
        }
        for used in crate::opt_string_cfg::instr_uses(instr) {
            self.check_reg(&name, used, vregs);
        }
        self.track_address(function, instr, addresses);
        self.check_memory(function, instr, addresses);
    }
    fn track_address(
        &mut self,
        function: &MirFunction,
        instr: &MirInstr,
        addresses: &mut HashMap<MirVReg, Address>,
    ) {
        let Some(dest) = crate::opt::defined_vreg(instr) else {
            return;
        };
        let next = match instr {
            MirInstr::SlotAddr { slot, .. } => {
                if slot.index() < function.slots.len() {
                    addresses.insert(
                        dest,
                        Address {
                            root: Root::Slot(slot.index()),
                            offset: Some(0),
                        },
                    );
                } else {
                    let name = function.name.clone();
                    self.error("E0712", format!("function `{name}` uses missing slot"));
                    addresses.remove(&dest);
                }
                return;
            }
            MirInstr::GlobalAddr { global, .. } => {
                let found = self
                    .program
                    .globals
                    .iter()
                    .position(|entry| entry.id == *global);
                if let Some(index) = found {
                    addresses.insert(
                        dest,
                        Address {
                            root: Root::Global(index),
                            offset: Some(0),
                        },
                    );
                } else {
                    let name = function.name.clone();
                    self.error("E0712", format!("function `{name}` uses missing global"));
                    addresses.remove(&dest);
                }
                return;
            }
            MirInstr::Copy { source, .. } => addresses.get(source).copied(),
            MirInstr::Offset { base, bytes, .. } => addresses.get(base).map(|addr| Address {
                root: addr.root,
                offset: addr.offset.and_then(|value| value.checked_add(*bytes)),
            }),
            MirInstr::Index { base, .. } => addresses.get(base).map(|addr| Address {
                root: addr.root,
                offset: None,
            }),
            _ => None,
        };
        if let Some(address) = next {
            addresses.insert(dest, address);
        } else {
            addresses.remove(&dest);
        }
    }
    fn check_memory(
        &mut self,
        function: &MirFunction,
        instr: &MirInstr,
        addresses: &HashMap<MirVReg, Address>,
    ) {
        let Some(width) = access_width(instr) else {
            return;
        };
        let aligned = !matches!(instr, MirInstr::MemCopy { .. });
        match instr {
            MirInstr::Load { address, .. }
            | MirInstr::Store { address, .. }
            | MirInstr::LoadBe { address, .. }
            | MirInstr::StoreBe { address, .. }
            | MirInstr::Zero { address, .. } => {
                self.check_access(function, *address, width, aligned, addresses);
            }
            MirInstr::MemCopy { dest, source, .. } => {
                self.check_access(function, *dest, width, false, addresses);
                self.check_access(function, *source, width, false, addresses);
                self.check_overlap(function, *dest, *source, width, addresses);
            }
            _ => {}
        }
    }
    fn root_geometry(&self, function: &MirFunction, root: Root) -> Option<(u64, u32)> {
        match root {
            Root::Slot(index) => function
                .slots
                .get(index)
                .map(|slot| (u64::from(slot.bytes), slot.align)),
            Root::Global(index) => self
                .program
                .globals
                .get(index)
                .map(|global| (u64::from(global.bytes), global.align)),
        }
    }
    fn check_access(
        &mut self,
        function: &MirFunction,
        reg: MirVReg,
        width: u64,
        aligned: bool,
        addresses: &HashMap<MirVReg, Address>,
    ) {
        let name = function.name.clone();
        let Some(addr) = addresses.get(&reg) else {
            return;
        };
        let Some((bytes, align)) = self.root_geometry(function, addr.root) else {
            return;
        };
        let Some(offset) = addr.offset else {
            return;
        };
        let Some(end) = offset.checked_add_unsigned(width) else {
            self.error("E0713", format!("function `{name}` overflows access"));
            return;
        };
        if offset < 0 || end.cast_unsigned() > bytes {
            self.error("E0713", format!("function `{name}` accesses out of bounds"));
            return;
        }
        if aligned && width >= 32 && (align < 64 || offset.cast_unsigned() % width != 0) {
            self.error(
                "E0714",
                format!("function `{name}` has unaligned cache access"),
            );
        }
    }
    fn check_overlap(
        &mut self,
        function: &MirFunction,
        dest: MirVReg,
        source: MirVReg,
        bytes: u64,
        addresses: &HashMap<MirVReg, Address>,
    ) {
        let (Some(dest), Some(source)) = (addresses.get(&dest), addresses.get(&source)) else {
            return;
        };
        if dest.root != source.root || bytes == 0 {
            return;
        }
        let (Some(dest_offset), Some(source_offset)) = (dest.offset, source.offset) else {
            return;
        };
        if dest_offset == source_offset {
            return;
        }
        let (Some(dest_end), Some(source_end)) = (
            dest_offset.checked_add_unsigned(bytes),
            source_offset.checked_add_unsigned(bytes),
        ) else {
            return;
        };
        if dest_offset < source_end && source_offset < dest_end {
            let name = function.name.clone();
            self.error("E0715", format!("function `{name}` has overlapping copy"));
        }
    }
}
