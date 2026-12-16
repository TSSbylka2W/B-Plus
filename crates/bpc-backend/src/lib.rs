#![forbid(unsafe_code)]

mod abi;
mod atomic_runtime;
mod codegen;
mod codegen_dll;
mod codegen_pe;
mod elf;
mod emit;
mod emit_div;
mod emit_expr;
mod emit_inline;
mod emit_mem;
mod emit_opt;
mod emit_regs;
mod emit_typed;
mod emit_util;
mod error;
mod event;
mod exports;
mod file_runtime;
mod imports;
mod input_runtime;
mod layout;
mod magic;
mod memory_runtime;
mod net_runtime;
mod net_udp;
mod pe;
mod regalloc;
mod regalloc_scan;
mod runtime;
mod simd_runtime;
mod stdlib_runtime;
mod string_runtime;
mod text;
mod win_assert;
mod win_atomics;
mod win_ffi;
mod win_file;
mod win_iocp;
mod win_memory;
mod win_net;
mod win_net_io;
mod win_net_udp;
mod win_runtime;
mod win_stdlib;
mod win_string;
mod win_thread;
pub mod x64;

pub use codegen::compile_elf;
pub use codegen_dll::compile_dll;
pub use codegen_pe::compile_pe;
pub use error::BackendError;

#[cfg(test)]
mod backend_tests;
