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

fn run_global_init(vm: &mut Vm<'_>, name: &str) -> Result<(), VmError> {
    if name == "__bpc_main" {
        return Ok(());
    }
    let init = vm
        .program
        .functions
        .iter()
        .find(|function| function.name == "__bpc_main")
        .map(|function| function.id);
    if let Some(id) = init {
        vm.call(id, &[], None)?;
    }
    Ok(())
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
    run_global_init(&mut vm, name)?;
    let entry = program
        .functions
        .iter()
        .find(|function| function.name == name)
        .ok_or_else(|| VmError::new(format!("program has no function `{name}`")))?;
    vm.call(entry.id, args, None)?;
    Ok(VmOutput { stdout: vm.output })
}

pub fn run_function_capture(
    program: &MirProgram,
    name: &str,
    args: &[u64],
    input: &[u8],
    services: crate::services::VmServices,
) -> (Result<(), VmError>, Vec<u8>) {
    let mut vm = Vm::new(program, input, services);
    vm.setup_globals();
    if let Err(error) = run_global_init(&mut vm, name) {
        return (Err(error), vm.output);
    }
    let Some(entry) = program
        .functions
        .iter()
        .find(|function| function.name == name)
    else {
        let error = VmError::new(format!("program has no function `{name}`"));
        return (Err(error), vm.output);
    };
    let result = vm.call(entry.id, args, None).map(|_| ());
    (result, vm.output)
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
    pub(crate) probe: Option<Box<dyn crate::debug::DebugProbe>>,
    pub(crate) last_function: Option<bpc_hir::FunctionId>,
    pub(crate) last_block: u32,
    pub(crate) last_instr: u32,
    steps: u64,
    depth: usize,
}
mod exec_part1;
