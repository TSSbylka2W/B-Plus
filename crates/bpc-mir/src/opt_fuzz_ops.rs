use crate::ids::MirVReg;
use crate::ir::MirInstr;
use crate::opt_fuzz_gen::{Generator, addr_type, i64_type, push_const};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{IntKind, Ty};

pub fn push_random_op(
    generator: &mut Generator,
    instrs: &mut Vec<MirInstr>,
    base: MirVReg,
    index: MirVReg,
    eight: MirVReg,
    accumulators: [MirVReg; 2],
) {
    let left = accumulators[generator.pick(2)];
    let dest = accumulators[generator.pick(2)];
    match generator.pick(9) {
        0..=2 => push_arithmetic_op(generator, instrs, index, accumulators, left, dest),
        3..=5 => push_memory_op(generator, instrs, base, index, left, dest),
        _ => push_misc_op(generator, instrs, index, eight, left, dest),
    }
}

fn push_arithmetic_op(
    generator: &mut Generator,
    instrs: &mut Vec<MirInstr>,
    index: MirVReg,
    accumulators: [MirVReg; 2],
    left: MirVReg,
    dest: MirVReg,
) {
    if generator.pick(3) == 0 {
        let value = generator.next() % 9;
        let tmp = push_const(generator, instrs, value);
        instrs.push(MirInstr::Binary {
            dest,
            op: BinaryOp::Add,
            left,
            right: tmp,
        });
        return;
    }
    let ops = [
        BinaryOp::Add,
        BinaryOp::Subtract,
        BinaryOp::Multiply,
        BinaryOp::BitXor,
        BinaryOp::BitAnd,
        BinaryOp::BitOr,
    ];
    let op = ops[generator.pick(ops.len())];
    let right = accumulators[generator.pick(2)];
    let operand = if generator.pick(2) == 0 { right } else { index };
    instrs.push(MirInstr::Binary {
        dest,
        op,
        left,
        right: operand,
    });
}

fn push_memory_op(
    generator: &mut Generator,
    instrs: &mut Vec<MirInstr>,
    base: MirVReg,
    index: MirVReg,
    left: MirVReg,
    dest: MirVReg,
) {
    let address = generator.fresh(addr_type());
    instrs.push(MirInstr::Index {
        dest: address,
        base,
        index,
        scale: 8,
    });
    if generator.pick(3) == 0 {
        instrs.push(MirInstr::Load {
            dest,
            address,
            ty: i64_type(),
        });
    } else {
        instrs.push(MirInstr::Store {
            address,
            value: left,
            ty: i64_type(),
        });
    }
}

fn push_misc_op(
    generator: &mut Generator,
    instrs: &mut Vec<MirInstr>,
    index: MirVReg,
    eight: MirVReg,
    left: MirVReg,
    dest: MirVReg,
) {
    match generator.pick(4) {
        0 => {
            let flag = generator.fresh(Ty::Bool);
            let value = generator.next() % 11;
            let rhs = push_const(generator, instrs, value);
            instrs.push(MirInstr::Binary {
                dest: flag,
                op: BinaryOp::Less,
                left,
                right: rhs,
            });
            instrs.push(MirInstr::Select {
                dest,
                condition: flag,
                then_value: left,
                else_value: rhs,
            });
        }
        1 => {
            let truncated = generator.fresh(Ty::Int(IntKind::U8));
            instrs.push(MirInstr::Cast {
                dest: truncated,
                operand: left,
                target: Ty::Int(IntKind::U8),
            });
            instrs.push(MirInstr::Cast {
                dest,
                operand: truncated,
                target: i64_type(),
            });
        }
        2 => {
            instrs.push(MirInstr::Copy { dest, source: left });
        }
        _ => {
            instrs.push(MirInstr::BoundsCheck {
                index,
                length: eight,
            });
            instrs.push(MirInstr::Unary {
                dest,
                op: UnaryOp::Negate,
                operand: left,
            });
        }
    }
}
