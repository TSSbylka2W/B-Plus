use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift, Xmm};

pub fn find_byte(asm: &mut Assembler, text: Reg, byte: Reg, start: Reg) {
    let not_found = asm.label();
    let finish = asm.label();
    let found_pre = asm.label();
    let pre_loop = asm.label();
    let pre_check = asm.label();
    let pre_next = asm.label();
    let vec_setup = asm.label();
    let vec_loop = asm.label();
    let vec_next = asm.label();

    asm.push(Reg::Rbx);
    asm.push(Reg::R12);
    asm.push(Reg::R13);
    asm.push(Reg::R14);
    asm.push(Reg::R15);
    asm.push(Reg::Rsi);
    asm.push(Reg::Rdi);

    asm.mov_reg(Reg::R12, text);
    asm.mov_reg(Reg::R13, byte);
    asm.alu_imm32(AluOp::And, Reg::R13, 0xFF);
    asm.mov_reg(Reg::Rbx, start);
    asm.test(Reg::Rbx, Reg::Rbx);
    asm.jump_if(Cond::Less, not_found);
    asm.test(Reg::R13, Reg::R13);
    asm.jump_if(Cond::Equal, not_found);
    asm.mov_reg(Reg::R14, Reg::R12);
    asm.zero_reg(Reg::R15);

    asm.bind(pre_loop);
    asm.movzx8_mem(Reg::Rax, Mem::new(Reg::R14, 0));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, not_found);
    asm.alu_reg(AluOp::Compare, Reg::R15, Reg::Rbx);
    asm.jump_if(Cond::Below, pre_next);
    asm.bind(pre_check);
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::R13);
    asm.jump_if(Cond::Equal, found_pre);
    asm.bind(pre_next);
    asm.inc(Reg::R14);
    asm.inc(Reg::R15);
    asm.mov_reg(Reg::Rax, Reg::R14);
    asm.alu_imm32(AluOp::And, Reg::Rax, 15);
    asm.jump_if(Cond::NotEqual, pre_loop);

    asm.bind(vec_setup);
    asm.mov_imm64(Reg::Rax, 0x0101_0101_0101_0101);
    asm.imul(Reg::R13, Reg::Rax);
    asm.movq_xmm(Xmm::X0, Reg::R13);
    asm.punpcklqdq(Xmm::X0, Xmm::X0);
    asm.pxor_xmm(Xmm::X1, Xmm::X1);

    asm.bind(vec_loop);
    asm.movdqu_xmm_mem(Xmm::X2, Mem::new(Reg::R14, 0));
    asm.movdqa_xmm(Xmm::X3, Xmm::X2);
    asm.pcmpeqb_xmm(Xmm::X2, Xmm::X0);
    asm.pcmpeqb_xmm(Xmm::X3, Xmm::X1);
    asm.pmovmskb_gp(Reg::R8, Xmm::X2);
    asm.pmovmskb_gp(Reg::R9, Xmm::X3);
    asm.mov_reg(Reg::R10, Reg::R8);
    asm.alu_reg(AluOp::Or, Reg::R10, Reg::R9);
    asm.test32(Reg::R10, Reg::R10);
    asm.jump_if(Cond::Equal, vec_next);
    asm.bsf32(Reg::Rdx, Reg::R10);
    asm.mov_reg(Reg::Rcx, Reg::Rdx);
    asm.mov_imm64(Reg::R11, 1);
    asm.shift_cl(Shift::Left, Reg::R11);
    asm.test(Reg::R8, Reg::R11);
    asm.jump_if(Cond::Equal, not_found);
    asm.mov_reg(Reg::Rax, Reg::R15);
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rdx);
    asm.jump(finish);

    asm.bind(vec_next);
    asm.alu_imm32(AluOp::Add, Reg::R14, 16);
    asm.alu_imm32(AluOp::Add, Reg::R15, 16);
    asm.jump(vec_loop);

    asm.bind(found_pre);
    asm.mov_reg(Reg::Rax, Reg::R15);
    asm.bind(finish);
    asm.pop(Reg::Rdi);
    asm.pop(Reg::Rsi);
    asm.pop(Reg::R15);
    asm.pop(Reg::R14);
    asm.pop(Reg::R13);
    asm.pop(Reg::R12);
    asm.pop(Reg::Rbx);
    asm.ret();

    asm.bind(not_found);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.jump(finish);
}
