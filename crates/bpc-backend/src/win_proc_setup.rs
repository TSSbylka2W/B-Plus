use crate::imports::Imports;
use crate::layout::Layout;
use crate::win_proc::{
    F_ARGS, F_CMDUTF8, F_CMDWIDE, F_HJOB, F_HPROCESS, F_HREAD, F_HTHREAD, F_HWRITE, F_JOBINFO,
    F_PINFO, F_PROGRAM, F_SA, F_STARTUP, F_TMP1, F_TMP2, F_TMP3, F_TMP4,
};
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const CP_UTF8: u64 = 65001;
const CREATE_NO_WINDOW: u64 = 0x0800_0000;
const STARTF_USESTDHANDLES: i32 = 0x100;
const STD_INPUT_HANDLE: u64 = u64::MAX - 9;

fn emit_len(asm: &mut Assembler) {
    let scan = asm.label();
    let done = asm.label();
    asm.mov_reg(Reg::R8, Reg::Rax);
    asm.mov_imm64(Reg::R9, 0);
    asm.bind(scan);
    asm.movzx8_mem(Reg::R10, Mem::new(Reg::R8, 0));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, done);
    asm.inc(Reg::R8);
    asm.inc(Reg::R9);
    asm.jump(scan);
    asm.bind(done);
}

fn emit_copy_loop(asm: &mut Assembler, source: Reg, count: Reg) {
    let copy = asm.label();
    let done = asm.label();
    asm.bind(copy);
    asm.test(count, count);
    asm.jump_if(Cond::Equal, done);
    asm.movzx8_mem(Reg::R11, Mem::new(source, 0));
    asm.mov_mem_reg8(Mem::new(Reg::Rdi, 0), Reg::R11);
    asm.inc(source);
    asm.inc(Reg::Rdi);
    asm.dec(count);
    asm.jump(copy);
    asm.bind(done);
}

fn build_command(asm: &mut Assembler, imports: &Imports, layout: &Layout, fail: usize) {
    let args_empty = asm.label();

    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_PROGRAM));
    emit_len(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_TMP1), Reg::R9);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_ARGS));
    emit_len(asm);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_TMP2), Reg::R9);

    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_TMP1));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_TMP2));
    asm.alu_reg(AluOp::Add, Reg::Rcx, Reg::R10);
    asm.alu_imm32(AluOp::Add, Reg::Rcx, 2);
    asm.call_label(layout.alloc());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_CMDUTF8), Reg::Rax);
    asm.mov_reg(Reg::Rdi, Reg::Rax);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, F_PROGRAM));
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_TMP1));
    emit_copy_loop(asm, Reg::R8, Reg::R10);
    asm.mov_reg_mem(Reg::R10, Mem::new(Reg::Rbp, F_TMP2));
    asm.test(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, args_empty);
    asm.mov_imm64(Reg::Rax, u64::from(b' '));
    asm.mov_mem_reg8(Mem::new(Reg::Rdi, 0), Reg::Rax);
    asm.inc(Reg::Rdi);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, F_ARGS));
    emit_copy_loop(asm, Reg::R8, Reg::R10);
    asm.bind(args_empty);
    asm.mov_mem_imm8(Mem::new(Reg::Rdi, 0), 0);

    asm.mov_imm64(Reg::Rcx, CP_UTF8);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, F_CMDUTF8));
    asm.mov_imm64(Reg::R9, u64::MAX);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 40), Reg::Rax);
    asm.call_import(imports.multi_byte_to_wide_char);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_TMP3), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.alu_reg(AluOp::Add, Reg::Rcx, Reg::Rcx);
    asm.call_label(layout.alloc());
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_CMDWIDE), Reg::Rax);
    asm.mov_imm64(Reg::Rcx, CP_UTF8);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, F_CMDUTF8));
    asm.mov_imm64(Reg::R9, u64::MAX);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_TMP3));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 40), Reg::Rax);
    asm.call_import(imports.multi_byte_to_wide_char);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::LessEqual, fail);
}

fn create_handles(asm: &mut Assembler, imports: &Imports, fail: usize) {
    let no_job = asm.label();
    let job_ok = asm.label();

    for slot in 0..6 {
        asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_SA + slot * 4), 0);
    }
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_SA), 24);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_SA + 16), 1);
    asm.lea(Reg::Rcx, Mem::new(Reg::Rbp, F_HREAD));
    asm.lea(Reg::Rdx, Mem::new(Reg::Rbp, F_HWRITE));
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, F_SA));
    asm.mov_imm64(Reg::R9, 0);
    asm.call_import(imports.create_pipe);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail);

    asm.mov_imm64(Reg::Rcx, STD_INPUT_HANDLE);
    asm.call_import(imports.get_std_handle);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_TMP4), Reg::Rax);

    for slot in 0..13 {
        asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_STARTUP + slot * 8), 0);
    }
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_STARTUP), 104);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_STARTUP + 60), STARTF_USESTDHANDLES);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_TMP4));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_STARTUP + 80), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_HWRITE));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_STARTUP + 88), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_STARTUP + 96), Reg::Rax);
    for slot in 0..3 {
        asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_PINFO + slot * 8), 0);
    }

    asm.mov_imm64(Reg::Rcx, 0);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.call_import(imports.create_job_object);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_HJOB), Reg::Rax);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, no_job);
    asm.mov_imm64(Reg::Rax, 0);
    for slot in 0..18 {
        asm.mov_mem_reg(Mem::new(Reg::Rbp, F_JOBINFO + slot * 8), Reg::Rax);
    }
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_JOBINFO + 16), 0x2000);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HJOB));
    asm.mov_imm64(Reg::Rdx, 9);
    asm.lea(Reg::R8, Mem::new(Reg::Rbp, F_JOBINFO));
    asm.mov_imm64(Reg::R9, 144);
    asm.call_import(imports.set_information_job_object);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, job_ok);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HJOB));
    asm.call_import(imports.close_handle);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_HJOB), 0);
    asm.jump(no_job);
    asm.bind(job_ok);
    asm.bind(no_job);
}

pub fn create_process(asm: &mut Assembler, imports: &Imports, layout: &Layout, fail: usize) {
    let spawned = asm.label();
    let skip_fail_r = asm.label();
    let skip_fail_w = asm.label();
    let skip_fail_job = asm.label();
    let skip_ok_thread = asm.label();
    let skip_ok_w = asm.label();
    let job_set = asm.label();
    build_command(asm, imports, layout, fail);
    create_handles(asm, imports, fail);

    asm.mov_imm64(Reg::Rcx, 0);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, F_CMDWIDE));
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
    asm.mov_imm64(Reg::Rax, 1);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.mov_imm64(Reg::Rax, CREATE_NO_WINDOW);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 40), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 0);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 48), Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 56), Reg::Rax);
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, F_STARTUP));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 64), Reg::Rax);
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, F_PINFO));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 72), Reg::Rax);
    asm.call_import(imports.create_process);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, spawned);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HREAD));
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, skip_fail_r);
    asm.call_import(imports.close_handle);
    asm.bind(skip_fail_r);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HWRITE));
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, skip_fail_w);
    asm.call_import(imports.close_handle);
    asm.bind(skip_fail_w);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HJOB));
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, skip_fail_job);
    asm.call_import(imports.close_handle);
    asm.bind(skip_fail_job);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_HJOB), 0);
    asm.jump(fail);

    asm.bind(spawned);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_PINFO));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_HPROCESS), Reg::Rax);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, F_PINFO + 8));
    asm.mov_mem_reg(Mem::new(Reg::Rbp, F_HTHREAD), Reg::Rax);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HJOB));
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, job_set);
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, F_HPROCESS));
    asm.call_import(imports.assign_process_to_job_object);
    asm.bind(job_set);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HTHREAD));
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, skip_ok_thread);
    asm.call_import(imports.close_handle);
    asm.bind(skip_ok_thread);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_HTHREAD), 0);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, F_HWRITE));
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::Equal, skip_ok_w);
    asm.call_import(imports.close_handle);
    asm.bind(skip_ok_w);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, F_HWRITE), 0);
}
