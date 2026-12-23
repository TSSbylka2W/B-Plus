#![forbid(unsafe_code)]

mod analysis;
mod analysis_origin;
mod analysis_ptr;
mod context;
pub mod driver;
mod emit_bounds;
mod emit_call;
mod emit_cast;
mod emit_division;
mod emit_fn;
mod emit_helpers;
mod emit_instr;
mod emit_mem;
mod emit_module;
mod emit_ops;
mod emit_proof;
mod emit_rotate;
mod emit_scan;
mod emit_select;
mod emit_store;
mod emit_targets;
mod emit_term;
mod emit_vector;
mod emit_vector_simd;
mod error;
mod fast_functions;
mod runtime;
mod runtime_alloc;
mod runtime_defs;
mod runtime_find;
mod runtime_mem;
mod runtime_perf;
mod runtime_string;
mod runtime_sync;
mod runtime_thread;
mod secret;
mod signatures;
mod signatures_align;
mod ssa;
mod ssa_cfg;
mod ssa_live;
mod support;

pub use driver::{clang_available, clang_program, compile_ir};
pub use error::LlvmError;

pub fn emit(program: &bpc_mir::MirProgram) -> Result<String, LlvmError> {
    emit_module::emit(program, default_triple())
}

pub fn default_triple() -> &'static str {
    if cfg!(windows) {
        "x86_64-pc-windows-gnu"
    } else {
        "x86_64-unknown-linux-gnu"
    }
}

pub fn emit_with_triple(program: &bpc_mir::MirProgram, triple: &str) -> Result<String, LlvmError> {
    emit_module::emit(program, triple)
}

#[cfg(test)]
mod emitter_div_tests;
#[cfg(test)]
mod emitter_tests;
#[cfg(test)]
mod optimization_tests;
#[cfg(test)]
mod proof_tests;
#[cfg(test)]
mod runtime_find_tests;
#[cfg(test)]
mod secret_tests;
#[cfg(test)]
mod sync_tests;
