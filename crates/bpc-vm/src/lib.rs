#![forbid(unsafe_code)]

mod builtins;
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
mod stdlib;
mod stdlib_perf;
mod system;
mod text;
mod threads;
mod uring;
mod value;

pub use error::VmError;
pub fn implements_builtin(kind: bpc_hir::BuiltinFunction) -> bool {
    system::is_system_builtin(kind)
}
pub use exec::{VmOutput, run_program, run_program_with_input, uses_stdin};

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
