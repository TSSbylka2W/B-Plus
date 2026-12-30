use crate::layout::Layout;
use crate::x64::{Assembler, Cond, Mem, Reg};
use bpc_hir::BuiltinFunction;

pub fn emit(asm: &mut Assembler, kind: BuiltinFunction, layout: &mut Layout) {
    if crate::asm_runtime::emit_io(asm, kind, Reg::Rdi, Reg::Rsi) {
        return;
    }
    if crate::parallel_runtime::emit_posix(asm, kind) {
        return;
    }
    if emit_net_or_file(asm, kind, layout) {
        return;
    }
    if unsupported_kind(kind) {
        unsupported(asm);
        return;
    }
    emit_core(asm, kind, layout);
    emit_system(asm, kind, layout);
}

fn emit_core(asm: &mut Assembler, kind: BuiltinFunction, layout: &mut Layout) {
    match kind {
        BuiltinFunction::Print => crate::print_runtime::print(asm, layout),
        BuiltinFunction::PrintI64 => crate::print_runtime::print_i64(asm, layout),
        BuiltinFunction::PrintBool => crate::stdlib_runtime::print_bool(asm, layout),
        BuiltinFunction::Len => len(asm),
        BuiltinFunction::Strlen => crate::stdlib_runtime::strlen(asm),
        BuiltinFunction::Strcmp => crate::stdlib_runtime::strcmp(asm),
        BuiltinFunction::AbsI64 => crate::stdlib_runtime::abs_i64(asm),
        BuiltinFunction::CtzI64 => crate::stdlib_runtime::ctz_i64(asm),
        BuiltinFunction::MinI64 => crate::stdlib_runtime::min_i64(asm),
        BuiltinFunction::MaxI64 => crate::stdlib_runtime::max_i64(asm),
        BuiltinFunction::CheckedAddI64 => {
            crate::intrinsic_runtime::checked_add_value(asm, Reg::Rdi, Reg::Rsi);
        }
        BuiltinFunction::CheckedAddI64Ok => {
            crate::intrinsic_runtime::checked_add_ok(asm, Reg::Rdi, Reg::Rsi);
        }
        BuiltinFunction::CheckedMulI64 => {
            crate::intrinsic_runtime::checked_mul_value(asm, Reg::Rdi, Reg::Rsi);
        }
        BuiltinFunction::CheckedMulI64Ok => {
            crate::intrinsic_runtime::checked_mul_ok(asm, Reg::Rdi, Reg::Rsi);
        }
        BuiltinFunction::SaturatingAddI64 => {
            crate::intrinsic_runtime::saturating_add(asm, Reg::Rdi, Reg::Rsi);
        }
        BuiltinFunction::SaturatingMulI64 => {
            crate::intrinsic_runtime::saturating_mul(asm, Reg::Rdi, Reg::Rsi);
        }
        BuiltinFunction::ReadI64 => crate::input_runtime::read_i64(asm, layout),
        BuiltinFunction::ReadLine => crate::input_runtime::read_line(asm, layout),
        BuiltinFunction::MemAlloc | BuiltinFunction::MemAllocZeroed => {
            crate::memory_runtime::mem_alloc(asm, layout.alloc());
        }
        BuiltinFunction::ArenaAlloc => crate::memory_runtime::arena_alloc(asm),
        BuiltinFunction::MemFree => crate::memory_runtime::mem_free(asm),
        BuiltinFunction::MemFreeSecret => crate::memory_runtime::mem_free_secret(asm),
        BuiltinFunction::MemMarkSecret => crate::memory_runtime::mem_mark_secret(asm),
        BuiltinFunction::MemConstEq | BuiltinFunction::SecretEqCt => {
            crate::memory_runtime::mem_const_eq(asm);
        }
        BuiltinFunction::MemCopy => crate::memory_runtime::mem_copy(asm),
        BuiltinFunction::MemSet => crate::memory_runtime::mem_set(asm),
        BuiltinFunction::MemReadU8 => crate::memory_runtime::mem_read_u8(asm),
        BuiltinFunction::MemWriteU8 => crate::memory_runtime::mem_write_u8(asm),
        BuiltinFunction::MemReadI64 => crate::memory_runtime::mem_read_i64(asm),
        BuiltinFunction::MemWriteI64 => crate::memory_runtime::mem_write_i64(asm),
        BuiltinFunction::MemFindHeaderEnd => {
            crate::simd_runtime::find_header_end(asm, Reg::Rdi, Reg::Rsi);
        }
        BuiltinFunction::TaintSliceChecked => {
            crate::perf_runtime::taint_slice_checked(asm, Reg::Rsi, Reg::Rdx, Reg::Rcx);
        }
        BuiltinFunction::MemFindPattern => {
            crate::perf_find::find_pattern(
                asm,
                Reg::Rdi,
                Reg::Rsi,
                Reg::Rdx,
                Reg::Rcx,
                layout.cpu_features(),
            );
        }
        BuiltinFunction::StrFindByte => {
            crate::perf_find_byte::find_byte(asm, Reg::Rdi, Reg::Rsi, Reg::Rdx);
        }
        BuiltinFunction::MemChecksum32 => {
            crate::perf_checksum::checksum32(asm, Reg::Rdi, Reg::Rsi, layout.cpu_features());
        }
        BuiltinFunction::PinCurrentThread => {
            crate::perf_runtime::pin_current_thread(asm, Reg::Rdi);
        }
        BuiltinFunction::MonotonicMs => crate::perf_runtime::monotonic_ms(asm),
        BuiltinFunction::StrConcat => crate::string_runtime::str_concat(asm, layout),
        BuiltinFunction::I64ToString => crate::string_runtime::i64_to_string(asm, layout),
        _ => {}
    }
}

fn emit_system(asm: &mut Assembler, kind: BuiltinFunction, layout: &mut Layout) {
    match kind {
        BuiltinFunction::ThreadSpawn => crate::linux_thread::spawn(asm),
        BuiltinFunction::ThreadJoin => crate::linux_thread::join(asm),
        BuiltinFunction::MmapOpen => crate::posix_system::mmap_open(asm),
        BuiltinFunction::MmapClose => crate::posix_system::mmap_close(asm),
        BuiltinFunction::BspRun => crate::posix_system::bsp_run(asm),
        BuiltinFunction::IoUringCreate => crate::uring_runtime::create(asm),
        BuiltinFunction::IoUringRecv => crate::uring_io::recv(asm),
        BuiltinFunction::IoUringSend => crate::uring_io::send(asm),
        BuiltinFunction::IoUringWait => crate::uring_io::wait(asm),
        BuiltinFunction::IoUringClose => crate::uring_runtime::close(asm),
        BuiltinFunction::FuncAddr => crate::atomic_runtime::func_addr(asm),
        BuiltinFunction::AtomicLoad => crate::atomic_runtime::atomic_load(asm),
        BuiltinFunction::AtomicStore => crate::atomic_runtime::atomic_store(asm),
        BuiltinFunction::AtomicAdd => crate::atomic_runtime::atomic_add(asm),
        BuiltinFunction::AtomicCas => crate::atomic_runtime::atomic_cas(asm),
        BuiltinFunction::AtomicFence => crate::atomic_runtime::atomic_fence(asm),
        BuiltinFunction::MutexLock => crate::atomic_runtime::mutex_lock(asm),
        BuiltinFunction::MutexUnlock => crate::atomic_runtime::mutex_unlock(asm),
        BuiltinFunction::FutexWait => crate::futex_runtime::wait(asm),
        BuiltinFunction::FutexWake => crate::futex_runtime::wake(asm),
        BuiltinFunction::Assert => assert(asm),
        BuiltinFunction::ProcExecCapture => crate::proc_runtime::emit(asm, layout),
        BuiltinFunction::NonceConsume
        | BuiltinFunction::MutexRank
        | BuiltinFunction::CpuPause
        | BuiltinFunction::CapNet
        | BuiltinFunction::CapNetRaw
        | BuiltinFunction::CapNetLocal
        | BuiltinFunction::CapFs
        | BuiltinFunction::CapGlobal
        | BuiltinFunction::CapFfi
        | BuiltinFunction::CapProc => zero(asm),
        _ => {}
    }
}

fn emit_net_or_file(asm: &mut Assembler, kind: BuiltinFunction, layout: &mut Layout) -> bool {
    match kind {
        BuiltinFunction::NetTcpListen => crate::net_runtime::tcp_listen(asm),
        BuiltinFunction::NetTcpAccept => crate::net_runtime::tcp_accept(asm),
        BuiltinFunction::NetTcpConnect => crate::net_runtime::tcp_connect(asm),
        BuiltinFunction::NetSend => crate::net_runtime::tcp_send(asm),
        BuiltinFunction::NetRecv => crate::net_runtime::tcp_recv(asm),
        BuiltinFunction::NetClose => crate::net_runtime::close(asm),
        BuiltinFunction::NetUdpBind => crate::net_udp::udp_bind(asm),
        BuiltinFunction::NetLocalPort => crate::net_runtime::local_port(asm),
        BuiltinFunction::NetUdpSendTo => crate::net_udp::udp_send_to(asm),
        BuiltinFunction::NetUdpRecvFrom => crate::net_udp::udp_recv_from(asm),
        BuiltinFunction::NetSetNonblocking => crate::net_runtime::set_nonblocking(asm),
        BuiltinFunction::NetSetTimeout => crate::net_runtime::set_timeout(asm),
        BuiltinFunction::NetTcpConnectTimeout => crate::net_runtime::tcp_connect_timeout(asm),
        BuiltinFunction::RawNetOpen => crate::raw_net_runtime::open(asm),
        BuiltinFunction::RawNetRecv => crate::raw_net_runtime::recv(asm),
        BuiltinFunction::RawNetSend => crate::raw_net_runtime::send(asm),
        BuiltinFunction::RawNetClose => crate::raw_net_runtime::close(asm),
        BuiltinFunction::CsprngFill => crate::csprng_runtime::csprng_fill(asm),
        BuiltinFunction::SanitizeString | BuiltinFunction::SanitizeI64 => sanitize(asm),
        BuiltinFunction::FileOpen => crate::file_runtime::file_open(asm),
        BuiltinFunction::FileRead => crate::file_runtime::file_read(asm),
        BuiltinFunction::FileWrite => crate::file_runtime::file_write(asm),
        BuiltinFunction::FileClose => crate::file_runtime::file_close(asm),
        BuiltinFunction::FileSize => crate::file_runtime::file_size(asm),
        BuiltinFunction::FileExists => crate::file_runtime::file_exists(asm),
        BuiltinFunction::FileRemove => crate::file_runtime::file_remove(asm),
        BuiltinFunction::ReadFile => crate::file_runtime::read_file(asm, layout),
        BuiltinFunction::WriteFile => crate::file_runtime::write_file(asm, false),
        BuiltinFunction::AppendFile => crate::file_runtime::write_file(asm, true),
        BuiltinFunction::FileList => crate::file_dir::unix_file_list(asm, layout),
        BuiltinFunction::FileMakeDir => crate::file_dir::unix_file_make_dir(asm, layout),
        _ => return false,
    }
    true
}

fn sanitize(asm: &mut Assembler) {
    asm.mov_reg(Reg::Rax, Reg::Rdi);
    asm.ret();
}

fn unsupported_kind(kind: BuiltinFunction) -> bool {
    matches!(
        kind,
        BuiltinFunction::DllOpen
            | BuiltinFunction::DllSym
            | BuiltinFunction::CCall
            | BuiltinFunction::NetIocpCreate
            | BuiltinFunction::NetIocpAssociate
            | BuiltinFunction::NetIocpRecv
            | BuiltinFunction::NetIocpSend
            | BuiltinFunction::NetIocpWait
            | BuiltinFunction::AfXdpOpen
            | BuiltinFunction::AfXdpRecv
            | BuiltinFunction::AfXdpSend
            | BuiltinFunction::AfXdpClose
            | BuiltinFunction::RioOpen
            | BuiltinFunction::RioRecv
            | BuiltinFunction::RioSend
            | BuiltinFunction::RioWait
            | BuiltinFunction::RioClose
    )
}

fn unsupported(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

fn zero(asm: &mut Assembler) {
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

fn len(asm: &mut Assembler) {
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rdi, 8));
    asm.ret();
}

pub const BOUNDS_MESSAGE: &[u8] = b"panic: index out of bounds\n";
pub const ARITH_MESSAGE: &[u8] = b"panic: division by zero\n";

pub use crate::runtime_alloc::{emit_abort, emit_alloc, emit_read_byte};

fn assert(asm: &mut Assembler) {
    let ok = asm.label();
    asm.test(Reg::Rdi, Reg::Rdi);
    asm.jump_if(Cond::NotEqual, ok);
    asm.mov_imm64(Reg::Rax, 60);
    asm.mov_imm64(Reg::Rdi, 1);
    asm.syscall();
    asm.bind(ok);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}
