use crate::error::VmError;
use crate::exec::VmOutput;
use bpc_hir::FunctionId;
use bpc_mir::{MirFunction, MirProgram};

pub const DEBUG_ABORT_MESSAGE: &str = "debug session ended";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepAction {
    Continue,
    Abort,
}

pub struct DebugStep<'a> {
    pub program: &'a MirProgram,
    pub function: &'a MirFunction,
    pub block: usize,
    pub instr: usize,
    pub regs: &'a [u64],
    pub depth: usize,
}

pub trait DebugProbe {
    fn on_call(&mut self, function: &MirFunction, depth: usize) -> StepAction;
    fn on_step(&mut self, step: &DebugStep<'_>) -> StepAction;
    fn on_return(&mut self, function: FunctionId, depth: usize, result: Option<u64>) -> StepAction;
}

pub fn run_debug(
    program: &MirProgram,
    input: &[u8],
    services: crate::services::VmServices,
    probe: Box<dyn DebugProbe>,
) -> Result<VmOutput, VmError> {
    let mut vm = crate::exec::Vm::new(program, input, services);
    vm.probe = Some(probe);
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
    match vm.call(entry.id, &[], None) {
        Ok(_) => Ok(VmOutput { stdout: vm.output }),
        Err(error) => Err(match vm.debug_location() {
            Some(location) => error.with_location(location),
            None => error,
        }),
    }
}
