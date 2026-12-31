use crate::x64::{AluOp, Assembler, Cond, Reg, Shift};
use crate::{X64Error, X64Machine, X64Width, decode_x64, run_x64};
use bpc_mir::SymbolicOutcome;
use bpc_mir::prove_bv_equal;
use bpc_mir::symbolic::{Arena, Bv, Lit};

fn machine_with(arena: &Arena, values: &[(usize, Bv)]) -> X64Machine {
    let mut regs: [Bv; 16] = std::array::from_fn(|_| arena.bv_const_width(0));
    for (index, value) in values {
        if let Some(slot) = regs.get_mut(*index) {
            *slot = value.clone();
        }
    }
    X64Machine::new(regs)
}

fn assert_proved(arena: &mut Arena, left: &Bv, right: &Bv) {
    assert_eq!(
        prove_bv_equal(arena, left, right),
        SymbolicOutcome::Proved
    );
}

#[test]
fn micro_decoder_reads_alu_encoding() {
    let mut asm = Assembler::new();
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx);
    let code = asm.finish();
    let decoded = decode_x64(&code.bytes);
    assert!(decoded.is_ok());
    let Ok(instructions) = decoded else {
        return;
    };
    assert_eq!(instructions.len(), 1);
    assert!(matches!(
        instructions[0],
        crate::X64Inst::Alu {
            op: AluOp::Add,
            dest: 0,
            src: 1,
            width: X64Width::W64
        }
    ));
}

#[test]
fn micro_decoder_rejects_memory_access() {
    assert_eq!(
        decode_x64(&[0x48, 0x8B, 0x00]),
        Err(X64Error::UnsupportedMemory)
    );
}

#[test]
fn x64_add_matches_mir_semantics() {
    let mut asm = Assembler::new();
    asm.alu_reg(AluOp::Add, Reg::Rax, Reg::Rcx);
    let code = asm.finish();
    let mut arena = Arena::new();
    let left = arena.bv_var();
    let right = arena.bv_var();
    let mut machine = machine_with(&arena, &[(0, left.clone()), (1, right.clone())]);
    let result = run_x64(&mut arena, &mut machine, &code.bytes);
    assert!(result.is_ok());
    let expected = arena.bv_add(&left, &right);
    assert_proved(&mut arena, &machine.regs[0], &expected);
}

#[test]
fn x64_subtract_has_correct_operand_order() {
    let mut asm = Assembler::new();
    asm.alu_reg(AluOp::Subtract, Reg::Rax, Reg::Rcx);
    let code = asm.finish();
    let mut arena = Arena::new();
    let left = arena.bv_var();
    let right = arena.bv_var();
    let mut machine = machine_with(&arena, &[(0, left.clone()), (1, right.clone())]);
    let result = run_x64(&mut arena, &mut machine, &code.bytes);
    assert!(result.is_ok());
    let expected = arena.bv_sub(&left, &right);
    assert_proved(&mut arena, &machine.regs[0], &expected);
    let reversed = arena.bv_sub(&right, &left);
    assert_ne!(
        prove_bv_equal(&mut arena, &machine.regs[0], &reversed),
        SymbolicOutcome::Proved
    );
}

#[test]
fn x64_imul_shift_movzx_match_mir_semantics() {
    let mut asm = Assembler::new();
    asm.imul(Reg::Rax, Reg::Rcx);
    let code = asm.finish();
    let mut arena = Arena::new();
    let left = arena.bv_var();
    let right = arena.bv_var();
    let mut machine = machine_with(&arena, &[(0, left.clone()), (1, right.clone())]);
    assert!(run_x64(&mut arena, &mut machine, &code.bytes).is_ok());
    let expected = arena.bv_mul(&left, &right);
    assert_proved(&mut arena, &machine.regs[0], &expected);

    let mut shift_asm = Assembler::new();
    shift_asm.shift_imm8(Shift::Left, Reg::Rax, 3);
    let shift_code = shift_asm.finish();
    let mut machine = machine_with(&arena, &[(0, left.clone())]);
    assert!(run_x64(&mut arena, &mut machine, &shift_code.bytes).is_ok());
    let three = arena.bv_const_width(3);
    let expected_shift = arena.bv_shl(&left, &three);
    assert_proved(&mut arena, &machine.regs[0], &expected_shift);

    let mut movzx_asm = Assembler::new();
    movzx_asm.movzx8(Reg::Rax, Reg::Rcx);
    let movzx_code = movzx_asm.finish();
    let mut machine = machine_with(&arena, &[(1, right.clone())]);
    assert!(run_x64(&mut arena, &mut machine, &movzx_code.bytes).is_ok());
    let mask = arena.bv_const_width(0xFF);
    let expected_movzx = arena.bv_and(&right, &mask);
    assert_proved(&mut arena, &machine.regs[0], &expected_movzx);
}

#[test]
fn x64_cmp_cmov_setcc_model_flags() {
    let mut asm = Assembler::new();
    asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rcx);
    asm.cmov(Cond::Less, Reg::Rax, Reg::Rdx);
    let code = asm.finish();
    let mut arena = Arena::new();
    let left = arena.bv_var();
    let right = arena.bv_var();
    let third = arena.bv_var();
    let mut machine = machine_with(
        &arena,
        &[
            (0, left.clone()),
            (1, right.clone()),
            (2, third.clone()),
        ],
    );
    assert!(run_x64(&mut arena, &mut machine, &code.bytes).is_ok());
    let less = arena.bv_slt(&left, &right);
    let expected = arena.bv_ite(less, &third, &left);
    assert_proved(&mut arena, &machine.regs[0], &expected);

    let mut set_asm = Assembler::new();
    set_asm.alu_reg(AluOp::Compare, Reg::Rax, Reg::Rcx);
    set_asm.setcc(Cond::Equal, Reg::Rdx);
    set_asm.movzx8(Reg::Rdx, Reg::Rdx);
    let set_code = set_asm.finish();
    let mut machine = machine_with(&arena, &[(0, left.clone()), (1, right.clone())]);
    assert!(run_x64(&mut arena, &mut machine, &set_code.bytes).is_ok());
    let equal = arena.bv_equal(&left, &right);
    let expected_set = arena.bv_bool(equal);
    assert_proved(&mut arena, &machine.regs[2], &expected_set);
}

#[test]
fn x64_idiv_with_sign_extended_rdx_matches_debug_semantics() {
    let mut asm = Assembler::new();
    asm.idiv(Reg::Rcx);
    let code = asm.finish();
    let mut arena = Arena::new();
    let dividend = arena.bv_var();
    let sign = dividend.bits[63];
    let high = Bv {
        bits: [sign; 64],
    };
    let divisor = arena.bv_const_width(2);
    let mut machine = machine_with(
        &arena,
        &[(0, dividend.clone()), (1, divisor.clone()), (2, high)],
    );
    assert!(run_x64(&mut arena, &mut machine, &code.bytes).is_ok());
    let (quotient, remainder) = arena.bv_sdivrem(&dividend, &divisor);
    assert_proved(&mut arena, &machine.regs[0], &quotient);
    assert_proved(&mut arena, &machine.regs[2], &remainder);
}

#[test]
fn x64_sign_extension_helpers_are_exact() {
    let mut asm = Assembler::new();
    asm.movsxd_reg(Reg::Rax, Reg::Rcx);
    let code = asm.finish();
    let mut arena = Arena::new();
    let source = arena.bv_var();
    let mut machine = machine_with(&arena, &[(1, source.clone())]);
    assert!(run_x64(&mut arena, &mut machine, &code.bytes).is_ok());
    let sign = source.bits[31];
    let mut expected_bits = [Lit::FALSE; 64];
    for (index, bit) in expected_bits.iter_mut().enumerate() {
        *bit = if index < 32 { source.bits[index] } else { sign };
    }
    let expected = Bv { bits: expected_bits };
    assert_proved(&mut arena, &machine.regs[0], &expected);
}
