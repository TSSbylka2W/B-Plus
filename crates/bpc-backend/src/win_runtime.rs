use crate::imports::Imports;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Mem, Reg};
use bpc_hir::BuiltinFunction;

const HELPER_FRAME: i32 = 96;

pub fn emit(
    asm: &mut Assembler,
    kind: BuiltinFunction,
    helper: usize,
    layout: &mut Layout,
    imports: &Imports,
) {
    if crate::asm_runtime::emit_io(asm, kind, Reg::Rcx, Reg::Rdx) {
        return;
    }
    if crate::parallel_runtime::emit_win(asm, kind, layout, imports) {
        return;
    }
    if crate::win_perf::emit(asm, kind, layout, imports) || emit_file(asm, kind, layout, imports) {
        return;
    }
    emit_core(asm, kind, helper, layout);
    emit_system(asm, kind, layout, imports);
}

fn emit_core(asm: &mut Assembler, kind: BuiltinFunction, helper: usize, layout: &mut Layout) {
    match kind {
        BuiltinFunction::Print => crate::win_console::print(asm, helper, layout),
        BuiltinFunction::PrintI64 => crate::win_console::print_i64(asm, helper, layout),
        BuiltinFunction::PrintBool => crate::win_stdlib::print_bool(asm, helper, layout),
        BuiltinFunction::Len => len(asm),
        BuiltinFunction::Strlen => crate::win_stdlib::strlen(asm),
        BuiltinFunction::Strcmp => crate::win_stdlib::strcmp(asm),
        BuiltinFunction::AbsI64 => crate::win_stdlib::abs_i64(asm),
        BuiltinFunction::CtzI64 => crate::win_stdlib::ctz_i64(asm),
        BuiltinFunction::MinI64 => crate::win_stdlib::min_i64(asm),
        BuiltinFunction::MaxI64 => crate::win_stdlib::max_i64(asm),
        BuiltinFunction::CheckedAddI64 => {
            crate::intrinsic_runtime::checked_add_value(asm, Reg::Rcx, Reg::Rdx);
        }
        BuiltinFunction::CheckedAddI64Ok => {
            crate::intrinsic_runtime::checked_add_ok(asm, Reg::Rcx, Reg::Rdx);
        }
        BuiltinFunction::CheckedMulI64 => {
            crate::intrinsic_runtime::checked_mul_value(asm, Reg::Rcx, Reg::Rdx);
        }
        BuiltinFunction::CheckedMulI64Ok => {
            crate::intrinsic_runtime::checked_mul_ok(asm, Reg::Rcx, Reg::Rdx);
        }
        BuiltinFunction::SaturatingAddI64 => {
            crate::intrinsic_runtime::saturating_add(asm, Reg::Rcx, Reg::Rdx);
        }
        BuiltinFunction::SaturatingMulI64 => {
            crate::intrinsic_runtime::saturating_mul(asm, Reg::Rcx, Reg::Rdx);
        }
        BuiltinFunction::ReadI64 => crate::input_runtime::read_i64(asm, layout),
        BuiltinFunction::ReadLine => crate::input_runtime::read_line(asm, layout),
        BuiltinFunction::MemAlloc | BuiltinFunction::MemAllocZeroed => {
            crate::win_memory::mem_alloc(asm, layout.alloc());
        }
        BuiltinFunction::ArenaAlloc => crate::win_memory::arena_alloc(asm),
        BuiltinFunction::MemFree => crate::win_memory::mem_free(asm),
        BuiltinFunction::MemFreeSecret => crate::win_memory::mem_free_secret(asm),
        BuiltinFunction::MemMarkSecret => crate::win_memory::mem_mark_secret(asm),
        BuiltinFunction::MemConstEq | BuiltinFunction::SecretEqCt => {
            crate::win_memory::mem_const_eq(asm);
        }
        BuiltinFunction::MemCopy => crate::win_memory::mem_copy(asm),
        BuiltinFunction::MemSet => crate::win_memory::mem_set(asm),
        BuiltinFunction::MemReadU8 => crate::win_memory::mem_read_u8(asm),
        BuiltinFunction::MemWriteU8 => crate::win_memory::mem_write_u8(asm),
        BuiltinFunction::MemReadI64 => crate::win_memory::mem_read_i64(asm),
        BuiltinFunction::MemWriteI64 => crate::win_memory::mem_write_i64(asm),
        BuiltinFunction::MemFindHeaderEnd => {
            crate::simd_runtime::find_header_end(asm, Reg::Rcx, Reg::Rdx);
        }
        BuiltinFunction::StrConcat => crate::win_string::str_concat(asm, layout),
        BuiltinFunction::I64ToString => crate::win_string::i64_to_string(asm, layout),
        _ => {}
    }
}

fn emit_system(asm: &mut Assembler, kind: BuiltinFunction, layout: &mut Layout, imports: &Imports) {
    match kind {
        BuiltinFunction::DllOpen
        | BuiltinFunction::DllSym
        | BuiltinFunction::CCall
        | BuiltinFunction::IoUringCreate
        | BuiltinFunction::IoUringRecv
        | BuiltinFunction::IoUringSend
        | BuiltinFunction::IoUringWait
        | BuiltinFunction::IoUringClose
        | BuiltinFunction::AfXdpOpen
        | BuiltinFunction::AfXdpRecv
        | BuiltinFunction::AfXdpSend
        | BuiltinFunction::AfXdpClose
        | BuiltinFunction::RioOpen
        | BuiltinFunction::RioRecv
        | BuiltinFunction::RioSend
        | BuiltinFunction::RioWait
        | BuiltinFunction::RioClose => ret(asm, u64::MAX),
        BuiltinFunction::ThreadSpawn => crate::win_thread::spawn(asm, imports),
        BuiltinFunction::ThreadJoin => crate::win_thread::join(asm, imports),
        BuiltinFunction::NetIocpCreate => crate::win_iocp::create(asm, imports),
        BuiltinFunction::NetIocpAssociate => crate::win_iocp::associate(asm, imports),
        BuiltinFunction::NetIocpRecv => crate::win_iocp::recv(asm, imports),
        BuiltinFunction::NetIocpSend => crate::win_iocp::send(asm, imports),
        BuiltinFunction::NetIocpWait => crate::win_iocp::wait(asm, imports),
        BuiltinFunction::FuncAddr => crate::win_atomics::func_addr(asm),
        BuiltinFunction::AtomicLoad => crate::win_atomics::atomic_load(asm),
        BuiltinFunction::AtomicStore => crate::win_atomics::atomic_store(asm),
        BuiltinFunction::AtomicAdd => crate::win_atomics::atomic_add(asm),
        BuiltinFunction::AtomicCas => crate::win_atomics::atomic_cas(asm),
        BuiltinFunction::AtomicFence => crate::win_atomics::atomic_fence(asm),
        BuiltinFunction::MutexLock => crate::win_atomics::mutex_lock(asm),
        BuiltinFunction::MutexUnlock => crate::win_atomics::mutex_unlock(asm),
        BuiltinFunction::MutexRank => crate::win_atomics::mutex_rank(asm),
        BuiltinFunction::FutexWait => crate::win_atomics::futex_wait(asm, imports),
        BuiltinFunction::FutexWake => crate::win_atomics::futex_wake(asm, imports),
        BuiltinFunction::Assert => crate::win_assert::assert(asm, imports),
        BuiltinFunction::RawNetOpen
        | BuiltinFunction::RawNetRecv
        | BuiltinFunction::RawNetSend
        | BuiltinFunction::RawNetClose => {
            crate::win_raw_net::emit(asm, imports, layout, kind);
        }
        BuiltinFunction::CsprngFill => crate::win_crypto::csprng_fill(asm, imports, layout),
        BuiltinFunction::SanitizeString | BuiltinFunction::SanitizeI64 => sanitize(asm),
        BuiltinFunction::ProcExecCapture => {
            crate::win_proc::proc_exec_capture(asm, imports, layout);
        }
        BuiltinFunction::NonceConsume
        | BuiltinFunction::CpuPause
        | BuiltinFunction::CapNet
        | BuiltinFunction::CapNetRaw
        | BuiltinFunction::CapNetLocal
        | BuiltinFunction::CapFs
        | BuiltinFunction::CapGlobal
        | BuiltinFunction::CapFfi
        | BuiltinFunction::CapProc => ret(asm, 0),
        _ => crate::win_net::emit(asm, imports, kind),
    }
}

fn emit_file(
    asm: &mut Assembler,
    kind: BuiltinFunction,
    layout: &mut Layout,
    imports: &Imports,
) -> bool {
    match kind {
        BuiltinFunction::FileOpen => crate::win_file::file_open(asm, imports),
        BuiltinFunction::FileRead => crate::win_file::file_read(asm, imports),
        BuiltinFunction::FileWrite => crate::win_file::file_write(asm, imports),
        BuiltinFunction::FileClose => crate::win_file::file_close(asm, imports),
        BuiltinFunction::FileSize => crate::win_file::file_size(asm, imports),
        BuiltinFunction::FileExists => crate::win_file::file_exists(asm, imports),
        BuiltinFunction::FileRemove => crate::win_file::file_remove(asm, imports),
        BuiltinFunction::ReadFile => crate::win_file::read_file(asm, imports, layout),
        BuiltinFunction::WriteFile => crate::win_file::write_file(asm, imports, false),
        BuiltinFunction::AppendFile => crate::win_file::write_file(asm, imports, true),
        BuiltinFunction::FileList => crate::file_dir::win_file_list(asm, layout, imports),
        BuiltinFunction::FileMakeDir => crate::file_dir::win_file_make_dir(asm, layout, imports),
        BuiltinFunction::MmapOpen => crate::win_system::mmap_open(asm, imports),
        BuiltinFunction::MmapClose => crate::win_system::mmap_close(asm, imports),
        BuiltinFunction::BspRun => crate::win_system::bsp_run(asm),
        _ => return false,
    }
    true
}

fn ret(asm: &mut Assembler, value: u64) {
    asm.mov_imm64(Reg::Rax, value);
    asm.ret();
}

fn sanitize(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rcx);
    asm.ret();
}

pub fn emit_alloc(asm: &mut Assembler, imports: &Imports, label: usize) {
    asm.bind(label);
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
    asm.mov_reg(Reg::Rax, Reg::Rcx);
    asm.alu_imm32(AluOp::Add, Reg::Rax, 4095);
    asm.alu_imm32(AluOp::And, Reg::Rax, -4096);
    asm.mov_imm64(Reg::Rcx, 0);
    asm.mov_reg(Reg::Rdx, Reg::Rax);
    asm.mov_imm64(Reg::R8, 0x3000);
    asm.mov_imm64(Reg::R9, 4);
    asm.call_import(imports.virtual_alloc);
    asm.leave();
    asm.ret();
}

fn len(asm: &mut Assembler) {
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rcx, 8));
    asm.ret();
}

pub fn emit_helper(asm: &mut Assembler, imports: &Imports, helper: usize) {
    asm.bind(helper);
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, HELPER_FRAME);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, u64::MAX - 10);
    asm.call_import(imports.get_std_handle);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -16));
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -32));
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.write_file);
    asm.leave();
    asm.ret();
}

pub use crate::win_console::{emit_abort, emit_read_byte};
