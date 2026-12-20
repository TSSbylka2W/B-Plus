use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, VectorOp, Xmm};

pub fn checksum32(asm: &mut Assembler, ptr: Reg, len: Reg, features: usize) {
    let block = asm.label();
    let tail = asm.label();
    let done = asm.label();
    let avx = asm.label();
    asm.mov_reg(Reg::R8, ptr);
    asm.mov_reg(Reg::R9, len);
    asm.zero_reg(Reg::R10);
    asm.mov_reg_mem(Reg::Rax, Mem::rip(features, 0));
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::NotEqual, avx);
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
    asm.bind(avx);
    emit_avx_checksum(asm, tail);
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

fn emit_avx_checksum(asm: &mut Assembler, tail: usize) {
    let block = asm.label();
    let reduce = asm.label();
    asm.avx_vector_reg(VectorOp::Xor, 1, Xmm::X2, Xmm::X2, Xmm::X2);
    asm.bind(block);
    asm.alu_imm32(AluOp::Compare, Reg::R9, 32);
    asm.jump_if(Cond::Below, reduce);
    asm.avx_movdqu_load(Xmm::X1, Mem::new(Reg::R8, 0));
    asm.avx_vector_reg(VectorOp::Xor, 1, Xmm::X0, Xmm::X0, Xmm::X0);
    asm.avx_vpsadbw_reg(Xmm::X0, Xmm::X1, Xmm::X0);
    asm.avx_vector_reg(VectorOp::Add, 8, Xmm::X2, Xmm::X2, Xmm::X0);
    asm.alu_imm32(AluOp::Add, Reg::R8, 32);
    asm.alu_imm32(AluOp::Subtract, Reg::R9, 32);
    asm.jump(block);
    asm.bind(reduce);
    asm.avx_vextracti128_high(Xmm::X0, Xmm::X2);
    asm.paddq_xmm(Xmm::X2, Xmm::X0);
    asm.movq_gp(Reg::Rax, Xmm::X2);
    asm.alu_reg(AluOp::Add, Reg::R10, Reg::Rax);
    asm.psrldq_xmm(Xmm::X2, 8);
    asm.movq_gp(Reg::Rax, Xmm::X2);
    asm.alu_reg(AluOp::Add, Reg::R10, Reg::Rax);
    asm.vzeroupper();
    asm.jump(tail);
}
