#![forbid(unsafe_code)]

mod abi;
mod codegen;
mod codegen_dll;
mod codegen_pe;
mod elf;
mod emit;
mod emit_expr;
mod emit_mem;
mod emit_typed;
mod error;
mod event;
mod exports;
mod imports;
mod layout;
mod pe;
mod runtime;
mod text;
mod win_runtime;
pub mod x64;

pub use codegen::compile_elf;
pub use codegen_dll::compile_dll;
pub use codegen_pe::compile_pe;
pub use error::BackendError;

#[cfg(test)]
mod backend_tests;
