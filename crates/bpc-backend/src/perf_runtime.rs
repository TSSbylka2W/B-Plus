use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift, Xmm};

pub fn taint_slice_checked(asm: &mut Assembler, offset: Reg, len: Reg, recv_len: Reg) {
    let fail = asm.label();
    asm.test(offset, offset);
    asm.jump_if(Cond::Less, fail);
    asm.test(len, len);
    asm.jump_if(Cond::Less, fail);
    asm.test(recv_len, recv_len);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg(Reg::R10, offset);
    asm.alu_reg(AluOp::Add, Reg::R10, len);
    asm.jump_if(Cond::Less, fail);
    asm.alu_reg(AluOp::Compare, Reg::R10, recv_len);
    asm.jump_if(Cond::Above, fail);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn find_pattern(asm: &mut Assembler, ptr: Reg, len: Reg, pat: Reg, pat_len: Reg) {
    let block = asm.label();
    let cand = asm.label();
    let verify = asm.label();
    let verify_more = asm.label();
    let verify_fail = asm.label();
    let next_block = asm.label();
    let tail = asm.label();
    let tail_next = asm.label();
    let tail_verify = asm.label();
    let found = asm.label();
    let finish = asm.label();
    let not_found = asm.label();
    set_pattern_registers(asm, ptr, len, pat, pat_len, not_found);
    asm.bind(block);
    asm.alu_reg(AluOp::Compare, Reg::R10, Reg::Rbx);
    asm.jump_if(Cond::Above, not_found);
    asm.mov_reg(Reg::Rax, Reg::R13);
    asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::R10);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 16);
    asm.jump_if(Cond::Below, tail);
    asm.lea(Reg::R8, Mem::with_index(Reg::R12, Reg::R10, 0));
    asm.movdqu_xmm_mem(Xmm::X1, Mem::with_index(Reg::R12, Reg::R10, 0));
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::R14, 0));
    asm.imul(Reg::Rax, Reg::R9);
    asm.movq_xmm(Xmm::X0, Reg::Rax);
    asm.punpcklqdq(Xmm::X0, Xmm::X0);
    asm.pcmpeqb_xmm(Xmm::X1, Xmm::X0);
    asm.pmovmskb_gp(Reg::R11, Xmm::X1);
    asm.bind(cand);
    asm.test32(Reg::R11, Reg::R11);
    asm.jump_if(Cond::Equal, next_block);
    asm.bsf32(Reg::Rdx, Reg::R11);
    asm.lea32(Reg::Rax, Mem::new(Reg::R11, -1));
    asm.alu_reg32(AluOp::And, Reg::R11, Reg::Rax);
    asm.mov_reg(Reg::Rsi, Reg::R10);
    asm.alu_reg(AluOp::Add, Reg::Rsi, Reg::Rdx);
    asm.alu_reg(AluOp::Compare, Reg::Rsi, Reg::Rbx);
    asm.jump_if(Cond::Above, not_found);
    asm.lea(Reg::R8, Mem::with_index(Reg::R12, Reg::Rsi, 0));
    asm.zero_reg(Reg::Rdi);
    asm.bind(verify);
    asm.alu_reg(AluOp::Compare, Reg::Rdi, Reg::R15);
    asm.jump_if(Cond::Equal, found);
    asm.movzx8_mem(Reg::Rax, Mem::with_index(Reg::R8, Reg::Rdi, 0));
    asm.movzx8_mem(Reg::Rdx, Mem::with_index(Reg::R14, Reg::Rdi, 0));
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rdx);
    asm.jump_if(Cond::NotEqual, verify_fail);
    asm.bind(verify_more);
    asm.inc(Reg::Rdi);
    asm.jump(verify);
    asm.bind(verify_fail);
    asm.jump(cand);
    asm.bind(next_block);
    asm.alu_imm32(AluOp::Add, Reg::R10, 16);
    asm.jump(block);
    asm.bind(tail);
    asm.alu_reg(AluOp::Compare, Reg::R10, Reg::Rbx);
    asm.jump_if(Cond::Above, not_found);
    asm.movzx8_mem(Reg::Rax, Mem::with_index(Reg::R12, Reg::R10, 0));
    asm.movzx8_mem(Reg::Rdx, Mem::new(Reg::R14, 0));
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rdx);
    asm.jump_if(Cond::NotEqual, tail_next);
    asm.mov_reg(Reg::Rsi, Reg::R10);
    asm.lea(Reg::R8, Mem::with_index(Reg::R12, Reg::R10, 0));
    asm.zero_reg(Reg::Rdi);
    asm.bind(tail_verify);
    asm.alu_reg(AluOp::Compare, Reg::Rdi, Reg::R15);
    asm.jump_if(Cond::Equal, found);
    asm.movzx8_mem(Reg::Rax, Mem::with_index(Reg::R8, Reg::Rdi, 0));
    asm.movzx8_mem(Reg::Rdx, Mem::with_index(Reg::R14, Reg::Rdi, 0));
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rdx);
    asm.jump_if(Cond::NotEqual, tail_next);
    asm.inc(Reg::Rdi);
    asm.jump(tail_verify);
    asm.bind(tail_next);
    asm.inc(Reg::R10);
    asm.jump(tail);
    asm.bind(found);
    asm.mov_reg(Reg::Rax, Reg::Rsi);
    asm.jump(finish);
    asm.bind(not_found);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.bind(finish);
    asm.pop(Reg::Rdi);
    asm.pop(Reg::Rsi);
    asm.pop(Reg::R15);
    asm.pop(Reg::R14);
    asm.pop(Reg::R13);
    asm.pop(Reg::R12);
    asm.pop(Reg::Rbx);
    asm.ret();
}

fn set_pattern_registers(
    asm: &mut Assembler,
    ptr: Reg,
    len: Reg,
    pat: Reg,
    pat_len: Reg,
    not_found: usize,
) {
    asm.push(Reg::Rbx);
    asm.push(Reg::R12);
    asm.push(Reg::R13);
    asm.push(Reg::R14);
    asm.push(Reg::R15);
    asm.push(Reg::Rsi);
    asm.push(Reg::Rdi);
    asm.mov_reg(Reg::R12, ptr);
    asm.mov_reg(Reg::R13, len);
    asm.mov_reg(Reg::R14, pat);
    asm.mov_reg(Reg::R15, pat_len);
    asm.test(Reg::R13, Reg::R13);
    asm.jump_if(Cond::LessEqual, not_found);
    asm.test(Reg::R15, Reg::R15);
    asm.jump_if(Cond::LessEqual, not_found);
    asm.alu_reg(AluOp::Compare, Reg::R15, Reg::R13);
    asm.jump_if(Cond::Above, not_found);
    asm.mov_reg(Reg::Rbx, Reg::R13);
    asm.alu_reg(AluOp::Subtract, Reg::Rbx, Reg::R15);
    asm.zero_reg(Reg::R10);
    asm.mov_imm64(Reg::R9, 0x0101_0101_0101_0101);
}

pub fn checksum32(asm: &mut Assembler, ptr: Reg, len: Reg) {
    let block = asm.label();
    let tail = asm.label();
    let done = asm.label();
    asm.mov_reg(Reg::R8, ptr);
    asm.mov_reg(Reg::R9, len);
    asm.zero_reg(Reg::R10);
    asm.bind(block);
    asm.alu_imm32(AluOp::Compare, Reg::R9, 16);
    asm.jump_if(Cond::Below, tail);
    asm.movdqu_xmm_mem(Xmm::X1, Mem::new(Reg::R8, 0));
    asm.pxor_xmm(Xmm::X0, Xmm::X0);
    asm.psadbw_xmm(Xmm::X1, Xmm::X0);
    asm.movq_gp(Reg::Rax, Xmm::X1);
    asm.alu_reg(AluOp::Add, Reg::R10, Reg::Rax);
    asm.psrldq_xmm(Xmm::X1, 8);
    asm.movq_gp(Reg::Rax, Xmm::X1);
    asm.alu_reg(AluOp::Add, Reg::R10, Reg::Rax);
    asm.alu_imm32(AluOp::Add, Reg::R8, 16);
    asm.alu_imm32(AluOp::Subtract, Reg::R9, 16);
    asm.jump(block);
    asm.bind(tail);
    asm.test(Reg::R9, Reg::R9);
    asm.jump_if(Cond::LessEqual, done);
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::R8, 0));
    asm.alu_reg(AluOp::Add, Reg::R10, Reg::Rax);
    asm.inc(Reg::R8);
    asm.dec(Reg::R9);
    asm.jump(tail);
    asm.bind(done);
    asm.mov_reg(Reg::Rax, Reg::R10);
    asm.ret();
}

pub fn monotonic_ms(asm: &mut Assembler) {
    let fail = asm.label();
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 32);
    asm.mov_imm64(Reg::Rax, 228);
    asm.mov_imm64(Reg::Rdi, 1);
    asm.mov_reg(Reg::Rsi, Reg::Rsp);
    asm.syscall();
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Less, fail);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rsp, 0));
    asm.mov_reg_mem(Reg::R9, Mem::new(Reg::Rsp, 8));
    asm.mov_imm64(Reg::R10, 1000);
    asm.imul(Reg::R8, Reg::R10);
    asm.mov_reg(Reg::Rax, Reg::R9);
    asm.zero_reg(Reg::Rdx);
    asm.mov_imm64(Reg::Rcx, 1_000_000);
    asm.div(Reg::Rcx);
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::R8);
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 32);
    asm.ret();
    asm.bind(fail);
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 32);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}

pub fn pin_current_thread(asm: &mut Assembler, core: Reg) {
    let fail = asm.label();
    asm.mov_reg(Reg::Rcx, core);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 0);
    asm.jump_if(Cond::Less, fail);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 63);
    asm.jump_if(Cond::Above, fail);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, 16);
    asm.mov_imm64(Reg::Rax, 1);
    asm.shift_cl(Shift::Left, Reg::Rax);
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 0), Reg::Rax);
    asm.mov_imm64(Reg::Rax, 203);
    asm.zero_reg(Reg::Rdi);
    asm.mov_imm64(Reg::Rsi, 8);
    asm.mov_reg(Reg::Rdx, Reg::Rsp);
    asm.syscall();
    asm.alu_imm32(AluOp::Add, Reg::Rsp, 16);
    asm.ret();
    asm.bind(fail);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.ret();
}
