#![forbid(unsafe_code)]

mod error;
mod exec;
mod memory;
mod text;
mod value;

pub use error::VmError;
pub use exec::{VmOutput, run_program};

#[cfg(test)]
mod vm_tests;
