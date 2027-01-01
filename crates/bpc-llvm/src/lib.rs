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
mod emit_event;
mod emit_fn;
mod emit_helpers;
mod emit_instr;
mod emit_mem;
mod emit_module;
mod emit_mulhigh;
mod profile_emit;
mod emit_ops;
mod emit_proof;
mod emit_rotate;
mod emit_scan;
mod emit_select;
mod emit_store;
mod emit_system;
mod emit_targets;
mod emit_term;
mod emit_vector;
mod emit_vector_simd;
mod emit_vector_simd_lanes;
mod emit_vector_simd_sat;
mod error;
mod fast_functions;
mod release_runtime;
mod runtime;
mod runtime_alloc;
mod runtime_defs;
mod runtime_find;
mod runtime_io;
mod runtime_mem;
mod runtime_params;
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

pub use context::{
    LOOP_PROTECT_UNROLL, LOOP_PROTECT_VECTORIZE, loop_protection, set_loop_protection,
    set_profile_instrument,
};
pub use profile_emit::set_profile_hits;
pub use driver::{clang_available, clang_program, compile_ir, compile_ir_release};
pub use error::LlvmError;

pub fn emit(program: &bpc_mir::MirProgram) -> Result<String, LlvmError> {
    emit_module::emit(program, default_triple(), false)
}

pub fn emit_release(program: &bpc_mir::MirProgram) -> Result<String, LlvmError> {
    emit_module::emit(program, default_triple(), true)
}

pub fn implements_builtin(kind: bpc_hir::BuiltinFunction) -> bool {
    runtime::implements_builtin(kind)
}

pub fn default_triple() -> &'static str {
    if cfg!(windows) {
        "x86_64-pc-windows-gnu"
    } else {
        "x86_64-unknown-linux-gnu"
    }
}

pub fn emit_with_triple(program: &bpc_mir::MirProgram, triple: &str) -> Result<String, LlvmError> {
    emit_module::emit(program, triple, false)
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
