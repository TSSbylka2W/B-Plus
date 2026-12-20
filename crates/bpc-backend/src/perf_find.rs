use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Xmm};

pub fn find_pattern(
    asm: &mut Assembler,
    ptr: Reg,
    len: Reg,
    pat: Reg,
    pat_len: Reg,
    features: usize,
) {
    let not_found = asm.label();
    let finish = asm.label();
    let found = asm.label();
    let tail = asm.label();
    let tail_verify = asm.label();
    let tail_next = asm.label();
    let avx = asm.label();
    set_pattern_registers(asm, ptr, len, pat, pat_len, not_found);
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::R14, 0));
    asm.imul(Reg::Rax, Reg::R9);
    asm.movq_xmm(Xmm::X0, Reg::Rax);
    asm.punpcklqdq(Xmm::X0, Xmm::X0);
    asm.mov_reg_mem(Reg::Rax, Mem::rip(features, 0));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, avx);
    emit_sse_scan(asm, tail, not_found, found);
    asm.bind(avx);
    emit_avx_scan(asm, tail, not_found, found);
    emit_scalar_tail(asm, tail, tail_verify, tail_next, found, not_found);
    asm.bind(found);
    asm.mov_reg(Reg::Rax, Reg::Rsi);
    asm.jump(finish);
    asm.bind(not_found);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.bind(finish);
    pop_registers(asm);
    asm.ret();
}

fn emit_sse_scan(asm: &mut Assembler, tail: usize, not_found: usize, found: usize) {
    let block = asm.label();
    let next_block = asm.label();
    asm.bind(block);
    asm.alu_reg(AluOp::Compare, Reg::R10, Reg::Rbx);
    asm.jump_if(Cond::Above, not_found);
    asm.mov_reg(Reg::Rax, Reg::R13);
    asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::R10);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 16);
    asm.jump_if(Cond::Below, tail);
    asm.movdqu_xmm_mem(Xmm::X1, Mem::with_index(Reg::R12, Reg::R10, 0));
    asm.pcmpeqb_xmm(Xmm::X1, Xmm::X0);
    asm.pmovmskb_gp(Reg::R11, Xmm::X1);
    emit_candidates(asm, found, not_found, next_block);
    asm.bind(next_block);
    asm.alu_imm32(AluOp::Add, Reg::R10, 16);
    asm.jump(block);
}

fn emit_avx_scan(asm: &mut Assembler, tail: usize, not_found: usize, found: usize) {
    let block = asm.label();
    let next_block = asm.label();
    let avx_tail = asm.label();
    let avx_found = asm.label();
    let avx_not_found = asm.label();
    asm.avx_vpbroadcastb_reg(Xmm::X0, Xmm::X0);
    asm.bind(block);
    asm.alu_reg(AluOp::Compare, Reg::R10, Reg::Rbx);
    asm.jump_if(Cond::Above, avx_not_found);
    asm.mov_reg(Reg::Rax, Reg::R13);
    asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::R10);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, 32);
    asm.jump_if(Cond::Below, avx_tail);
    asm.avx_movdqu_load(Xmm::X1, Mem::with_index(Reg::R12, Reg::R10, 0));
    asm.avx_pcmpeqb_reg(Xmm::X1, Xmm::X1, Xmm::X0);
    asm.avx_vptest_reg(Xmm::X1, Xmm::X1);
    asm.jump_if(Cond::Equal, next_block);
    asm.avx_vpmovmskb_gp(Reg::R11, Xmm::X1);
    emit_candidates(asm, avx_found, avx_not_found, next_block);
    asm.bind(next_block);
    asm.alu_imm32(AluOp::Add, Reg::R10, 32);
    asm.jump(block);
    asm.bind(avx_tail);
    asm.vzeroupper();
    asm.jump(tail);
    asm.bind(avx_found);
    asm.vzeroupper();
    asm.jump(found);
    asm.bind(avx_not_found);
    asm.vzeroupper();
    asm.jump(not_found);
}

fn emit_candidates(asm: &mut Assembler, found: usize, not_found: usize, next_block: usize) {
    let cand = asm.label();
    let verify = asm.label();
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
    asm.jump_if(Cond::NotEqual, cand);
    asm.inc(Reg::Rdi);
    asm.jump(verify);
}

fn emit_scalar_tail(
    asm: &mut Assembler,
    tail: usize,
    verify: usize,
    next: usize,
    found: usize,
    not_found: usize,
) {
    asm.bind(tail);
    asm.alu_reg(AluOp::Compare, Reg::R10, Reg::Rbx);
    asm.jump_if(Cond::Above, not_found);
    asm.movzx8_mem(Reg::Rax, Mem::with_index(Reg::R12, Reg::R10, 0));
    asm.movzx8_mem(Reg::Rdx, Mem::new(Reg::R14, 0));
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rdx);
    asm.jump_if(Cond::NotEqual, next);
    asm.mov_reg(Reg::Rsi, Reg::R10);
    asm.lea(Reg::R8, Mem::with_index(Reg::R12, Reg::R10, 0));
    asm.zero_reg(Reg::Rdi);
    asm.bind(verify);
    asm.alu_reg(AluOp::Compare, Reg::Rdi, Reg::R15);
    asm.jump_if(Cond::Equal, found);
    asm.movzx8_mem(Reg::Rax, Mem::with_index(Reg::R8, Reg::Rdi, 0));
    asm.movzx8_mem(Reg::Rdx, Mem::with_index(Reg::R14, Reg::Rdi, 0));
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rdx);
    asm.jump_if(Cond::NotEqual, next);
    asm.inc(Reg::Rdi);
    asm.jump(verify);
    asm.bind(next);
    asm.inc(Reg::R10);
    asm.jump(tail);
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

fn pop_registers(asm: &mut Assembler) {
    asm.pop(Reg::Rdi);
    asm.pop(Reg::Rsi);
    asm.pop(Reg::R15);
    asm.pop(Reg::R14);
    asm.pop(Reg::R13);
    asm.pop(Reg::R12);
    asm.pop(Reg::Rbx);
}
