use crate::imports::Imports;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

pub const FRAME: i32 = 672;
pub const F_PROGRAM: i32 = -8;
pub const F_ARGS: i32 = -16;
pub const F_TIMEOUT: i32 = -24;
pub const F_HREAD: i32 = -32;
pub const F_HWRITE: i32 = -40;
pub const F_HPROCESS: i32 = -48;
pub const F_HTHREAD: i32 = -56;
pub const F_OUTBUF: i32 = -64;
pub const F_OUTLEN: i32 = -72;
pub const F_EXIT: i32 = -80;
pub const F_TIMEDOUT: i32 = -88;
pub const F_DEADLINE: i32 = -96;
pub const F_AVAIL: i32 = -104;
pub const F_READ: i32 = -112;
pub const F_CMDUTF8: i32 = -120;
pub const F_CMDWIDE: i32 = -128;
pub const F_TMP1: i32 = -136;
pub const F_TMP2: i32 = -144;
pub const F_TMP3: i32 = -152;
pub const F_TMP4: i32 = -160;
pub const F_HJOB: i32 = -168;
pub const F_SA: i32 = -224;
pub const F_DIGIT_END: i32 = -240;
pub const F_PINFO: i32 = -288;
pub const F_STARTUP: i32 = -400;
pub const F_JOBINFO: i32 = -544;
pub const F_SAVED_RDI: i32 = -560;
const CAP: u64 = 1024 * 1024;
const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const MAX_TIMEOUT_MS: u64 = 600_000;
const MAX_TIMEOUT_MS_I32: i32 = 600_000;

fn close_if_open(asm: &mut Assembler, imports: &Imports, offset: i32) {
    let skip = asm.label();
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, offset));
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, skip);
    asm.call_import(imports.close_handle);
    asm.bind(skip);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, offset), 0);
}

fn peek(asm: &mut Assembler, imports: &Imports) {
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_AVAIL), 0);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HREAD));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, F_AVAIL));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 40), Reg::Rax);
    asm.call_import(imports.peek_named_pipe);
}

fn read_chunk(asm: &mut Assembler, imports: &Imports, fail: usize) {
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_READ), 0);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, F_OUTBUF));
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, F_OUTLEN));
    asm.alu_reg(AluOp::Add, Reg::Rdx, Reg::R11);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HREAD));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, F_TMP1));
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, F_READ));
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_import(imports.read_file);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_READ));
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, F_OUTLEN));
    asm.alu_reg(AluOp::Add, Reg::R11, Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_OUTLEN), Reg::R11);
}

fn take_available(asm: &mut Assembler, close: usize, ready: usize) {
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_AVAIL));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, close);
    asm.mov_imm64(Reg::Rax, CAP);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, F_OUTLEN));
    asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::R11);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, close);
    asm.mov_reg(Reg::R8, Reg::R10);
    asm.alu_reg(AluOp::Compare, Reg::R8, Reg::Rax);
    asm.jump_if(Cond::BelowEqual, ready);
    asm.mov_reg(Reg::R8, Reg::Rax);
    asm.bind(ready);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_TMP1), Reg::R8);
}

fn start_process(asm: &mut Assembler, imports: &Imports, layout: &Layout, fail: usize) {
    let default_timeout = asm.label();
    let clamp_timeout = asm.label();
    let timeout_ok = asm.label();

    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_SAVED_RDI), Reg::Rdi);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_PROGRAM), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_ARGS), Reg::R8);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_TIMEOUT), Reg::R9);
    for offset in [
        F_HREAD, F_HWRITE, F_HPROCESS, F_HTHREAD, F_HJOB, F_OUTLEN, F_TIMEDOUT,
    ] {
        asm.mov_mem_imm32(Mem::new(Reg::Rbp, offset), 0);
    }
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_EXIT), -1);

    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_TIMEOUT));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, default_timeout);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, MAX_TIMEOUT_MS_I32);
    asm.jump_if(Cond::Greater, clamp_timeout);
    asm.jump(timeout_ok);
    asm.bind(default_timeout);
    asm.mov_imm64(Reg::Rax, DEFAULT_TIMEOUT_MS);
    asm.jump(timeout_ok);
    asm.bind(clamp_timeout);
    asm.mov_imm64(Reg::Rax, MAX_TIMEOUT_MS);
    asm.bind(timeout_ok);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_TIMEOUT), Reg::Rax);

    asm.mov_imm64(Reg::Rcx, CAP);
    asm.call_label(layout.alloc());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_OUTBUF), Reg::Rax);

    crate::win_proc_setup::create_process(asm, imports, layout, fail);

    asm.call_import(imports.get_tick_count64);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_TIMEOUT));
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::R10);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_DEADLINE), Reg::Rax);
}

fn read_exit_code(asm: &mut Assembler, imports: &Imports, finish: usize) {
    let exit_fail = asm.label();
    let exit_done = asm.label();

    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_AVAIL), 0);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HPROCESS));
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, F_AVAIL));
    asm.call_import(imports.get_exit_code_process);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, exit_fail);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_AVAIL));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_EXIT), Reg::Rax);
    asm.jump(exit_done);
    asm.bind(exit_fail);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_EXIT), -1);
    asm.bind(exit_done);
    close_if_open(asm, imports, F_HPROCESS);
    asm.jump(finish);
}

fn timeout_process(asm: &mut Assembler, imports: &Imports, timeout_path: usize, finish: usize) {
    asm.bind(timeout_path);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_TIMEDOUT), 1);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_EXIT), -1);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HPROCESS));
    asm.mov_imm64(Reg::Rdx, 1);
    asm.call_import(imports.terminate_process);
    close_if_open(asm, imports, F_HJOB);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HPROCESS));
    asm.mov_imm64(Reg::Rdx, 5000);
    asm.call_import(imports.wait_for_single_object);
    close_if_open(asm, imports, F_HREAD);
    close_if_open(asm, imports, F_HPROCESS);
    asm.jump(finish);
}

pub fn proc_exec_capture(asm: &mut Assembler, imports: &Imports, layout: &mut Layout) {
    let fail_message = layout.string_label(asm, b"-1\n0\nfailed to start process");
    let fail = asm.label();
    let poll = asm.label();
    let no_peek = asm.label();
    let peek_ok = asm.label();
    let read_failed = asm.label();
    let drain = asm.label();
    let drain_loop = asm.label();
    let drain_close = asm.label();
    let drain_done = asm.label();
    let timeout_path = asm.label();
    let finish = asm.label();
    start_process(asm, imports, layout, fail);

    asm.bind(poll);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HREAD));
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, no_peek);
    peek(asm, imports);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, peek_ok);
    close_if_open(asm, imports, F_HREAD);
    asm.jump(no_peek);
    asm.bind(peek_ok);
    let poll_take_ready = asm.label();
    take_available(asm, no_peek, poll_take_ready);
    read_chunk(asm, imports, read_failed);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, F_OUTLEN));
    asm.mov_imm64(Reg::Rax, CAP);
    asm.alu_reg(AluOp::Compare, Reg::R11, Reg::Rax);
    asm.jump_if(Cond::Below, no_peek);
    close_if_open(asm, imports, F_HREAD);
    asm.jump(no_peek);
    asm.bind(read_failed);
    close_if_open(asm, imports, F_HREAD);
    asm.bind(no_peek);

    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HPROCESS));
    asm.mov_imm64(Reg::Rdx, 0);
    asm.call_import(imports.wait_for_single_object);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, drain);
    asm.call_import(imports.get_tick_count64);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_DEADLINE));
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R10);
    asm.jump_if(Cond::AboveEqual, timeout_path);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HPROCESS));
    asm.mov_imm64(Reg::Rdx, 5);
    asm.call_import(imports.wait_for_single_object);
    asm.jump(poll);

    asm.bind(drain);
    asm.bind(drain_loop);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HREAD));
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, drain_done);
    peek(asm, imports);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, drain_close);
    let drain_take_ready = asm.label();
    take_available(asm, drain_close, drain_take_ready);
    read_chunk(asm, imports, drain_close);
    asm.mov_reg_mem(Reg::R11, Mem::new(Reg::Rbp, F_OUTLEN));
    asm.mov_imm64(Reg::Rax, CAP);
    asm.alu_reg(AluOp::Compare, Reg::R11, Reg::Rax);
    asm.jump_if(Cond::Below, drain_loop);
    asm.bind(drain_close);
    close_if_open(asm, imports, F_HREAD);
    asm.bind(drain_done);

    read_exit_code(asm, imports, finish);
    timeout_process(asm, imports, timeout_path, finish);
    asm.bind(finish);
    close_if_open(asm, imports, F_HJOB);
    crate::win_proc_result::build(asm, layout, fail);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, F_SAVED_RDI));
    asm.leave();
    asm.ret();
    asm.bind(fail);
    asm.lea_rip(Reg::Rax, fail_message);
    asm.mov_reg_mem(Reg::Rdi, Mem::new(Reg::Rbp, F_SAVED_RDI));
    asm.leave();
    asm.ret();
}
