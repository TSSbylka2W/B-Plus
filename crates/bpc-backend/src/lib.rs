#![forbid(unsafe_code)]

mod abi;
pub mod aosoa;
mod asm_runtime;
mod atomic_runtime;
pub mod bitmask_ring;
pub mod bsp_runtime;
mod codegen;
mod codegen_dll;
mod codegen_free;
mod codegen_pe;
mod codegen_pe_bench;
mod codegen_pe_jit;
mod cpu_features;
mod csprng_runtime;
mod elf;
mod emit;
mod emit_addr;
mod emit_addr_eligible;
mod emit_addr_mem;
mod emit_binary;
mod emit_block;
mod emit_call;
mod emit_consts;
mod emit_copy;
mod emit_div;
mod emit_expr;
mod emit_inline;
mod emit_mem;
mod emit_mulhigh;
mod emit_offset;
mod emit_opt;
pub(crate) mod emit_proof;
mod emit_regs;
mod emit_scan;
mod emit_terminator;
mod emit_typed;
mod emit_util;
mod emit_vector;
mod emit_vector_cache;
mod emit_vector_compare;
mod emit_vector_lane;
mod emit_vector_scalar;
mod emit_vector_simd;
mod emit_vector_simd_ops;
mod emit_vector_simd_saturate;
mod emit_vector_simd_scalar;
mod error;
mod event;
mod exports;
mod file_dir;
mod file_runtime;
mod futex_runtime;
pub mod gpu_fma;
pub mod gpu_inline;
pub mod gpu_inline_remap;
mod imports;
mod imports_table;
mod input_runtime;
mod intrinsic_runtime;
mod layout;
mod linux_thread;
mod magic;
mod memory_runtime;
pub mod metal_transport;
pub mod micro_jit;
mod mmio_runtime;
mod net_runtime;
mod net_timeout;
mod net_udp;
mod parallel_runtime;
mod pe;
mod perf_checksum;
mod perf_find;
mod perf_find_byte;
mod perf_runtime;
mod posix_system;
mod print_runtime;
mod proc_runtime;
mod proc_runtime_prepare;
mod proc_runtime_result;
pub mod ptx;
mod raw_net_runtime;
mod regalloc;
mod regalloc_guard;
mod regalloc_loops;
mod regalloc_scan;
mod runtime;
mod runtime_alloc;
mod simd_runtime;
pub mod spirv;
mod stdlib_runtime;
mod string_runtime;
mod text;
mod uring_io;
mod uring_runtime;
mod verify_clobber;
mod verify_x64;
mod verify_x64_decode;
mod verify_x64_exec;
mod verify_x64_flags;
mod verify_x64_opcodes;
mod verify_x64_ops;
mod win_assert;
mod win_atomics;
mod win_console;
mod win_crypto;
mod win_file;
mod win_iocp;
mod win_memory;
mod win_net;
mod win_net_io;
mod win_net_timeout;
mod win_net_udp;
mod win_perf;
mod win_proc;
mod win_proc_result;
mod win_proc_setup;
mod win_raw_net;
mod win_runtime;
mod win_stdlib;
mod win_string;
mod win_system;
mod win_thread;
pub mod x64;

pub use codegen::compile_elf;
pub use codegen_dll::compile_dll;
pub use codegen_free::{FreestandingOptions, compile as compile_freestanding};
pub use codegen_pe::{compile_pe, compile_pe_bench};
pub use codegen_pe_jit::{bench_median_tsc, compile_bench_jit};
pub use error::BackendError;
pub use verify_clobber::{
    ClobberAbi, ClobberFinding, ClobberMask, ClobberReport, MASK_WORDS, register_name,
    verify_function_clobbers, verify_program_clobbers,
};
pub use verify_x64::{Inst as X64Inst, UnaryOp as X64UnaryOp, Width as X64Width, X64Error};
pub use verify_x64_decode::decode as decode_x64;
pub use verify_x64_exec::{Machine as X64Machine, run as run_x64};

pub fn implements_builtin(kind: bpc_hir::BuiltinFunction) -> bool {
    matches!(
        kind,
        bpc_hir::BuiltinFunction::AppendFile
            | bpc_hir::BuiltinFunction::MmapOpen
            | bpc_hir::BuiltinFunction::MmapClose
            | bpc_hir::BuiltinFunction::BspRun
            | bpc_hir::BuiltinFunction::AvailableParallelism
            | bpc_hir::BuiltinFunction::ParallelBatch
            | bpc_hir::BuiltinFunction::HybridStart
            | bpc_hir::BuiltinFunction::HybridFinish
    )
}

#[cfg(test)]
mod assembler_tests;
#[cfg(test)]
mod backend_tests;
#[cfg(test)]
mod backend_unit_tests;
#[cfg(test)]
mod div_tests;
#[cfg(test)]
mod freestanding_tests;
#[cfg(test)]
mod regalloc_guard_tests;
#[cfg(test)]
mod verify_clobber_tests;
#[cfg(test)]
mod verify_x64_tests;
