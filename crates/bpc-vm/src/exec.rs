use crate::error::VmError;
use crate::exec_ops::{bounds_check, select_instr};
use crate::float::{float_binary, float_negate};
use crate::frame::{self, Frame};
use crate::memory::Memory;
use crate::value::{binary, cast, reg, reg_type, set, unary};
use bpc_hir::FunctionId;
use bpc_mir::{MirFunction, MirInstr, MirProgram, MirTerminator};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;

const MAX_CALL_DEPTH: usize = 256;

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
    run_program_with_services(program, input, crate::services::VmServices::plain())
}

pub fn run_program_with_services(
    program: &MirProgram,
    input: &[u8],
    services: crate::services::VmServices,
) -> Result<VmOutput, VmError> {
    let mut vm = Vm::new(program, input, services);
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

pub fn run_function_with_services(
    program: &MirProgram,
    name: &str,
    args: &[u64],
    input: &[u8],
    services: crate::services::VmServices,
) -> Result<VmOutput, VmError> {
    let mut vm = Vm::new(program, input, services);
    vm.setup_globals();
    let entry = program
        .functions
        .iter()
        .find(|function| function.name == name)
        .ok_or_else(|| VmError::new(format!("program has no function `{name}`")))?;
    vm.call(entry.id, args, None)?;
    Ok(VmOutput { stdout: vm.output })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KernelArgument {
    Scalar(u64),
    Buffer(usize),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KernelOutcome {
    pub return_value: Option<u64>,
    pub buffers: Vec<Vec<u8>>,
}

pub fn run_kernel_reference(
    program: &MirProgram,
    name: &str,
    arguments: &[KernelArgument],
    buffers: &[Vec<u8>],
) -> Result<KernelOutcome, VmError> {
    let mut vm = Vm::new(program, &[], crate::services::VmServices::plain());
    vm.setup_globals();
    let entry_id = program
        .functions
        .iter()
        .find(|function| function.name == name)
        .ok_or_else(|| VmError::new(format!("program has no function `{name}`")))?
        .id;
    let mut addresses = Vec::with_capacity(buffers.len());
    for bytes in buffers {
        let address = vm.memory.alloc_bytes_aligned(bytes.len().max(1), 64);
        vm.memory.write_bytes(address, bytes)?;
        addresses.push(address);
    }
    let mut resolved = Vec::with_capacity(arguments.len());
    for argument in arguments {
        resolved.push(match *argument {
            KernelArgument::Scalar(value) => value,
            KernelArgument::Buffer(index) => *addresses
                .get(index)
                .ok_or_else(|| VmError::new("kernel buffer index out of range"))?,
        });
    }
    let return_value = vm.call(entry_id, &resolved, None)?;
    let mut outputs = Vec::with_capacity(addresses.len());
    for (address, bytes) in addresses.iter().zip(buffers.iter()) {
        outputs.push(vm.memory.read_bytes(*address, bytes.len())?);
    }
    Ok(KernelOutcome {
        return_value,
        buffers: outputs,
    })
}

fn eval_binary(
    function: &MirFunction,
    op: BinaryOp,
    left: bpc_mir::MirVReg,
    right: bpc_mir::MirVReg,
    regs: &[u64],
) -> Result<u64, VmError> {
    let left_value = reg(regs, left)?;
    let right_value = reg(regs, right)?;
    let left_ty = reg_type(function, left);
    if left_ty.is_float() {
        return float_binary(op, left_value, right_value);
    }
    let unsigned = matches!(&left_ty, Ty::Int(kind) if !kind.is_signed());
    binary(op, left_value, right_value, unsigned)
}

pub struct Vm<'a> {
    pub program: &'a MirProgram,
    pub memory: Memory,
    pub output: Vec<u8>,
    pub globals: Vec<(bpc_hir::GlobalId, u64)>,
    pub strings: Vec<(String, u64)>,
    pub input: &'a [u8],
    pub input_pos: usize,
    pub(crate) net: crate::net::NetState,
    pub(crate) files: crate::file_io::FileState,
    pub(crate) threads: crate::threads::ThreadState,
    pub(crate) mmaps: crate::system::MmapTable,
    pub(crate) services: crate::services::VmServices,
    steps: u64,
    depth: usize,
}

impl<'a> Vm<'a> {
    fn new(
        program: &'a MirProgram,
        input: &'a [u8],
        services: crate::services::VmServices,
    ) -> Self {
        Self {
            program,
            memory: Memory::new(),
            output: Vec::new(),
            globals: Vec::new(),
            strings: Vec::new(),
            input,
            input_pos: 0,
            net: crate::net::NetState::new(),
            files: crate::file_io::FileState::new(),
            threads: crate::threads::ThreadState::new(),
            mmaps: crate::system::MmapTable::new(),
            services,
            steps: 0,
            depth: 0,
        }
    }

    fn setup_globals(&mut self) {
        for global in &self.program.globals {
            let bytes = usize::try_from(global.bytes).unwrap_or(0).max(1);
            let align = usize::try_from(global.align).unwrap_or(1).max(1);
            let address = self.memory.alloc_bytes_aligned(bytes, align);
            self.globals.push((global.id, address));
        }
    }

    pub fn call(
        &mut self,
        id: FunctionId,
        args: &[u64],
        sret: Option<u64>,
    ) -> Result<Option<u64>, VmError> {
        if self.depth >= MAX_CALL_DEPTH {
            return Err(VmError::new("call depth limit exceeded"));
        }
        self.depth += 1;
        let result = self.call_inner(id, args, sret);
        self.depth -= 1;
        result
    }

    fn call_inner(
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
        let frame = frame::allocate(&mut self.memory, &function)?;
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
                    return Ok(result);
                }
                MirTerminator::Unreachable => {
                    return Err(VmError::new("reached unreachable MIR terminator"));
                }
            }
        }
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
                let value = eval_binary(function, *op, *left, *right, regs)?;
                set(regs, *dest, value)
            }
            MirInstr::MulHigh { dest, left, right } => {
                let lhs = u128::from(reg(regs, *left)?);
                let rhs = u128::from(reg(regs, *right)?);
                set(regs, *dest, ((lhs * rhs) >> 64) as u64)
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
                set(regs, *dest, u64::try_from(function.index()).unwrap_or(0))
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
            MirInstr::GlobalAddr { dest, global } => set(regs, *dest, self.global(*global)?),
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
            MirInstr::Load { .. }
            | MirInstr::Store { .. }
            | MirInstr::LoadBe { .. }
            | MirInstr::StoreBe { .. }
            | MirInstr::MemCopy { .. }
            | MirInstr::Zero { .. } => self.exec_memory(instr, regs),
            MirInstr::ReadEvent { dest, events } => {
                let value = self.read_event(events)?;
                set(regs, *dest, value)
            }
            MirInstr::BoundsCheck { index, length } => bounds_check(regs, *index, *length),
            MirInstr::VectorBinary { .. }
            | MirInstr::VectorUnary { .. }
            | MirInstr::VectorCompare { .. }
            | MirInstr::VectorSimd { .. }
            | MirInstr::ScanEq { .. }
            | MirInstr::ShuffleLut { .. } => self.exec_simd(instr, regs),
            MirInstr::Select {
                dest,
                condition,
                then_value,
                else_value,
            } => select_instr(regs, *dest, *condition, *then_value, *else_value),
            MirInstr::Opaque { dest, .. } => set(regs, *dest, 0),
            MirInstr::Prefetch { .. } => Ok(()),
        }
    }
}
