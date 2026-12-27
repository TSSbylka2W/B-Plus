use crate::imports::Imports;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};
use bpc_hir::BuiltinFunction;

const EXIT_FRAME: i32 = 64;
const NUMBER_FRAME: i32 = 128;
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
    if crate::win_perf::emit(asm, kind, layout, imports) || emit_file(asm, kind, layout, imports) {
        return;
    }
    match kind {
        BuiltinFunction::Print => print(asm, helper, layout),
        BuiltinFunction::PrintI64 => print_i64(asm, helper, layout),
        BuiltinFunction::PrintBool => crate::win_stdlib::print_bool(asm, helper, layout),
        BuiltinFunction::Len => len(asm),
        BuiltinFunction::Strlen => crate::win_stdlib::strlen(asm),
        BuiltinFunction::Strcmp => crate::win_stdlib::strcmp(asm),
        BuiltinFunction::AbsI64 => crate::win_stdlib::abs_i64(asm),
        BuiltinFunction::CtzI64 => crate::win_stdlib::ctz_i64(asm),
        BuiltinFunction::MinI64 => crate::win_stdlib::min_i64(asm),
        BuiltinFunction::MaxI64 => crate::win_stdlib::max_i64(asm),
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

fn print(asm: &mut Assembler, helper: usize, layout: &mut Layout) {
    let newline = layout.string_label(asm, b"\n");
    let scan = asm.label();
    let found = asm.label();
    let append = asm.label();
    let done = asm.label();
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, EXIT_FRAME);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_reg(Reg::Rax, Reg::Rcx);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R10, Mem::new(Reg::Rax, 0));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, found);
    asm.inc(Reg::Rax);
    asm.jump(scan);
    asm.bind(found);
    asm.mov_reg(Reg::Rdx, Reg::Rax);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, -8));
    asm.alu_reg(AluOp::Subtract, Reg::Rdx, Reg::R11);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdx);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.call_label(helper);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.test(Reg::Rdx, Reg::Rdx);
    asm.jump_if(Cond::Equal, append);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -8));
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rdx);
    asm.movzx8_mem(Reg::R10, Mem::new(Reg::Rax, -1));
    asm.alu_imm32(AluOp::Compare, Reg::R10, i32::from(b'\n'));
    asm.jump_if(Cond::Equal, done);
    asm.bind(append);
    asm.lea_rip(Reg::Rcx, newline);
    asm.mov_imm64(Reg::Rdx, 1);
    asm.call_label(helper);
    asm.bind(done);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}

fn print_i64(asm: &mut Assembler, helper: usize, layout: &mut Layout) {
    let newline = layout.string_label(asm, b"\n");
    let positive = asm.label();
    let digits = asm.label();
    let digits_done = asm.label();
    let write_out = asm.label();
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, NUMBER_FRAME);
    asm.mov_reg(Reg::R8, Reg::Rcx);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rax);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::NotSign, positive);
    asm.neg(Reg::R8);
    asm.mov_imm64(Reg::Rax, 1);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rax);
    asm.bind(positive);
    asm.lea(Reg::R10, Mem::new(Reg::Rbp, -48));
    asm.mov_imm64(Reg::R11, 0);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::NotEqual, digits);
    asm.mov_imm64(Reg::Rax, u64::from(b'0'));
    asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rax);
    asm.dec(Reg::R10);
    asm.inc(Reg::R11);
    asm.jump(digits_done);
    asm.bind(digits);
    asm.mov_reg(Reg::Rax, Reg::R8);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::Rcx, 10);
    asm.div(Reg::Rcx);
    asm.alu_imm32(AluOp::Add, Reg::Rdx, i32::from(b'0'));
    asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rdx);
    asm.dec(Reg::R10);
    asm.inc(Reg::R11);
    asm.mov_reg(Reg::R8, Reg::Rax);
    asm.test(Reg::R8, Reg::R8);
    asm.jump_if(Cond::NotEqual, digits);
    asm.bind(digits_done);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, write_out);
    asm.mov_imm64(Reg::Rax, u64::from(b'-'));
    asm.mov_mem_reg8(Mem::new(Reg::R10, 0), Reg::Rax);
    asm.dec(Reg::R10);
    asm.inc(Reg::R11);
    asm.bind(write_out);
    asm.lea(Reg::Rcx, Mem::new(Reg::R10, 1));
    asm.mov_reg(Reg::Rdx, Reg::R11);
    asm.call_label(helper);
    asm.lea_rip(Reg::Rcx, newline);
    asm.mov_imm64(Reg::Rdx, 1);
    asm.call_label(helper);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
}

pub use crate::win_console::{emit_abort, emit_read_byte};
