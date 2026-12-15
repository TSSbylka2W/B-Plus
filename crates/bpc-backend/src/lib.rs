#![forbid(unsafe_code)]

mod codegen;
mod elf;
mod emit;
mod emit_expr;
mod emit_mem;
mod error;
mod layout;
mod runtime;
mod text;
pub mod x64;

pub use codegen::compile_elf;
pub use error::BackendError;

#[cfg(test)]
mod backend_tests;
