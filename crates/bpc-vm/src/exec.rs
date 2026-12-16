use crate::error::VmError;
use crate::float::{float_binary, float_negate};
use crate::frame::{self, Frame};
use crate::memory::Memory;
use crate::value::{binary, cast, reg, reg_type, set, unary};
use bpc_hir::FunctionId;
use bpc_mir::{MirFunction, MirInstr, MirProgram, MirTerminator, MirVReg};
use bpc_parser::ast::UnaryOp;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VmOutput {
    pub stdout: Vec<u8>,
}

pub fn uses_stdin(program: &MirProgram) -> bool {
    program.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block
                .instrs
                .iter()
                .any(|instr| matches!(instr, MirInstr::ReadEvent { .. }))
        })
    })
}

pub fn run_program(program: &MirProgram) -> Result<VmOutput, VmError> {
    run_program_with_input(program, &[])
}

pub fn run_program_with_input(program: &MirProgram, input: &[u8]) -> Result<VmOutput, VmError> {
    let mut vm = Vm::new(program, input);
    vm.setup_globals();
    let entry = program
        .functions
        .iter()
        .find(|function| function.name == "__bpc_main")
        .or_else(|| {
            program
                .functions
                .iter()
                .find(|function| function.name == "main")
        })
        .ok_or_else(|| VmError::new("program has no entry function"))?;
    vm.call(entry.id, &[], None)?;
    Ok(VmOutput { stdout: vm.output })
}

pub struct Vm<'a> {
    pub program: &'a MirProgram,
    pub memory: Memory,
    pub output: Vec<u8>,
    pub globals: Vec<(bpc_hir::GlobalId, u64)>,
    pub strings: Vec<(String, u64)>,
    pub input: &'a [u8],
    pub input_pos: usize,
    stack_top: u64,
    steps: u64,
}

impl<'a> Vm<'a> {
    fn new(program: &'a MirProgram, input: &'a [u8]) -> Self {
        Self {
            program,
            memory: Memory::new(),
            output: Vec::new(),
            globals: Vec::new(),
            strings: Vec::new(),
            input,
            input_pos: 0,
            stack_top: 0,
            steps: 0,
        }
    }

    fn setup_globals(&mut self) {
        for global in &self.program.globals {
            let address = self.memory.alloc_words(global.words);
            self.globals.push((global.id, address));
        }
        self.stack_top = self.memory.end_address();
    }

    fn call(
        &mut self,
        id: FunctionId,
        args: &[u64],
        sret: Option<u64>,
    ) -> Result<Option<u64>, VmError> {
        let function = self
            .program
            .functions
            .iter()
            .find(|function| function.id == id)
            .cloned()
            .ok_or_else(|| VmError::new(format!("missing function {}", id.index())))?;
        let frame = frame::allocate(&mut self.memory, &mut self.stack_top, &function)?;
        let mut regs = vec![0_u64; function.vregs.len()];
        for (param, value) in function.params.iter().zip(args.iter()) {
            if let Some(slot) = regs.get_mut(param.index()) {
                *slot = *value;
            }
        }
        if let (Some(sret_reg), Some(address)) = (function.sret, sret)
            && let Some(slot) = regs.get_mut(sret_reg.index())
        {
            *slot = address;
        }
        let mut block = function.entry;
        loop {
            let Some(current) = function.blocks.get(block.index()) else {
                return Err(VmError::new(format!(
                    "function `{}` jumped to missing block {}",
                    function.name,
                    block.index()
                )));
            };
            for instr in &current.instrs {
                self.steps = self.steps.saturating_add(1);
                if self.steps > 50_000_000 {
                    return Err(VmError::new("execution step limit exceeded"));
                }
                self.execute(&function, instr, &mut regs, &frame)?;
            }
            let Some(terminator) = &current.terminator else {
                return Err(VmError::new(format!(
                    "function `{}` block {} has no terminator",
                    function.name,
                    block.index()
                )));
            };
            match terminator {
                MirTerminator::Goto(target) => block = *target,
                MirTerminator::Branch {
                    condition,
                    then_block,
                    else_block,
                } => {
                    let value = reg(&regs, *condition)?;
                    block = if value == 0 { *else_block } else { *then_block };
                }
                MirTerminator::Return(value) => {
                    let result = value.map(|item| reg(&regs, item)).transpose()?;
                    self.stack_top = frame.base;
                    return Ok(result);
                }
                MirTerminator::Unreachable => {
                    return Err(VmError::new("reached unreachable MIR terminator"));
                }
            }
        }
    }

    fn call_instr(
        &mut self,
        regs: &mut [u64],
        dest: Option<MirVReg>,
        callee: MirVReg,
        args: &[MirVReg],
        sret: Option<MirVReg>,
    ) -> Result<(), VmError> {
        let callee = reg(regs, callee)?;
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(reg(regs, *arg)?);
        }
        let sret = sret.map(|item| reg(regs, item)).transpose()?;
        let id = FunctionId::new(usize::try_from(callee).unwrap_or(usize::MAX));
        if let Some(result) = self.builtin(id, &values)? {
            if let Some(dest) = dest {
                set(regs, dest, result)?;
            }
        } else {
            let result = self.call(id, &values, sret)?;
            if let (Some(dest), Some(value)) = (dest, result) {
                set(regs, dest, value)?;
            }
        }
        Ok(())
    }

    fn execute(
        &mut self,
        function: &MirFunction,
        instr: &MirInstr,
        regs: &mut [u64],
        frame: &Frame,
    ) -> Result<(), VmError> {
        match instr {
            MirInstr::Const { dest, value } => {
                let value = self.constant(value)?;
                set(regs, *dest, value)
            }
            MirInstr::Copy { dest, source } => {
                let value = reg(regs, *source)?;
                set(regs, *dest, value)
            }
            MirInstr::Binary {
                dest,
                op,
                left,
                right,
            } => {
                let left_value = reg(regs, *left)?;
                let right_value = reg(regs, *right)?;
                let left_ty = reg_type(function, *left);
                let value = if left_ty.is_float() {
                    float_binary(*op, left_value, right_value)?
                } else {
                    binary(*op, left_value, right_value)?
                };
                set(regs, *dest, value)
            }
            MirInstr::Unary { dest, op, operand } => {
                let value = reg(regs, *operand)?;
                let ty = reg_type(function, *operand);
                let value = if ty.is_float() && matches!(op, UnaryOp::Negate) {
                    float_negate(value)
                } else {
                    unary(*op, value)
                };
                set(regs, *dest, value)
            }
            MirInstr::Cast {
                dest,
                operand,
                target,
            } => {
                let value = reg(regs, *operand)?;
                let source = reg_type(function, *operand);
                let value = cast(value, &source, target);
                set(regs, *dest, value)
            }
            MirInstr::FuncAddr { dest, function } => {
                let value = u64::try_from(function.index()).unwrap_or(0);
                set(regs, *dest, value)
            }
            MirInstr::Call {
                dest,
                callee,
                args,
                sret,
            } => self.call_instr(regs, *dest, *callee, args, *sret),
            MirInstr::SlotAddr { dest, slot } => {
                let offset = frame.offsets.get(slot.index()).copied().unwrap_or(0);
                set(regs, *dest, frame.base.saturating_add(offset))
            }
            MirInstr::GlobalAddr { dest, global } => {
                let value = self.global(*global)?;
                set(regs, *dest, value)
            }
            MirInstr::Offset { dest, base, bytes } => {
                let value = reg(regs, *base)?.wrapping_add_signed(*bytes);
                set(regs, *dest, value)
            }
            MirInstr::Index {
                dest,
                base,
                index,
                scale,
            } => {
                let base = reg(regs, *base)?;
                let index = reg(regs, *index)?;
                let value = base.wrapping_add(index.wrapping_mul(u64::from(*scale)));
                set(regs, *dest, value)
            }
            MirInstr::Load { dest, address } => {
                let address = reg(regs, *address)?;
                let value = self.memory.load(address)?;
                set(regs, *dest, value)
            }
            MirInstr::Store { address, value } => {
                let address = reg(regs, *address)?;
                let value = reg(regs, *value)?;
                self.memory.store(address, value)
            }
            MirInstr::ReadEvent { dest, events } => {
                let value = self.read_event(events)?;
                set(regs, *dest, value)
            }
            MirInstr::BoundsCheck { index, length } => bounds_check(regs, *index, *length),
            MirInstr::Opaque { dest, .. } => set(regs, *dest, 0),
        }
    }
}

fn bounds_check(regs: &[u64], index: MirVReg, length: MirVReg) -> Result<(), VmError> {
    let value = reg(regs, index)?;
    let bound = reg(regs, length)?;
    if value >= bound {
        return Err(VmError::new("index out of bounds"));
    }
    Ok(())
}
