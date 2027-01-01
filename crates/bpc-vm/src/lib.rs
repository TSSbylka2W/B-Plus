#![forbid(unsafe_code)]

mod builtins;
mod debug;
mod error;
mod exec;
mod exec_mem;
mod exec_ops;
mod exec_scan;
mod exec_simd;
mod exec_vector;
mod f32_bits;
mod file_io;
mod float;
mod frame;
mod hardware;
mod memory;
mod memory_ops;
mod net;
mod proc_io;
mod services;
mod services_fs;
mod stdlib;
mod stdlib_extra;
mod stdlib_perf;
mod system;
mod text;
mod threads;
mod uring;
mod value;

pub use error::{DebugLocation, VmError};
pub use debug::{DEBUG_ABORT_MESSAGE, DebugProbe, DebugStep, StepAction, run_debug};
pub fn implements_builtin(kind: bpc_hir::BuiltinFunction) -> bool {
    system::is_system_builtin(kind)
}
pub use exec::{
    KernelArgument, KernelOutcome, VmOutput, run_function_capture, run_function_with_services,
    run_kernel_reference, run_program, run_program_with_input, run_program_with_services,
    uses_stdin,
};
pub use services::VmServices;

#[cfg(test)]
mod std_parser_fuzz_tests;
#[cfg(test)]
mod vm_div_tests;
#[cfg(test)]
mod vm_runtime_tests;
#[cfg(test)]
mod vm_test_support;
#[cfg(test)]
mod vm_tests;
