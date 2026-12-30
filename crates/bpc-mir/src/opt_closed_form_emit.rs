use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_closed_form::Shape;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

const MAX_FAST_COUNT: i64 = 1_000_000_000;

fn fresh_i64(function: &mut MirFunction) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty: Ty::Int(IntKind::I64),
        unique: false,
        disjoint: false,
    });
    id
}

fn constant(function: &mut MirFunction, out: &mut Vec<MirInstr>, value: i64) -> MirVReg {
    let dest = fresh_i64(function);
    out.push(MirInstr::Const {
        dest,
        value: MirConst::Int(value.cast_unsigned()),
    });
    dest
}

fn binary(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    op: BinaryOp,
    left: MirVReg,
    right: MirVReg,
) -> MirVReg {
    let dest = fresh_i64(function);
    out.push(MirInstr::Binary {
        dest,
        op,
        left,
        right,
    });
    dest
}

fn select(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    condition: MirVReg,
    then_value: MirVReg,
    else_value: MirVReg,
) -> MirVReg {
    let dest = fresh_i64(function);
    out.push(MirInstr::Select {
        dest,
        condition,
        then_value,
        else_value,
    });
    dest
}

fn sum_k(function: &mut MirFunction, out: &mut Vec<MirInstr>, count: MirVReg) -> MirVReg {
    let one = constant(function, out, 1);
    let two = constant(function, out, 2);
    let count_minus = binary(function, out, BinaryOp::Subtract, count, one);
    let half_even = binary(function, out, BinaryOp::Divide, count, two);
    let even_product = binary(function, out, BinaryOp::Multiply, half_even, count_minus);
    let half_odd = binary(function, out, BinaryOp::Divide, count_minus, two);
    let odd_product = binary(function, out, BinaryOp::Multiply, count, half_odd);
    let parity = binary(function, out, BinaryOp::BitAnd, count, one);
    select(function, out, parity, odd_product, even_product)
}

fn sum_squares(function: &mut MirFunction, out: &mut Vec<MirInstr>, count: MirVReg) -> MirVReg {
    let one = constant(function, out, 1);
    let two = constant(function, out, 2);
    let three = constant(function, out, 3);
    let zero = constant(function, out, 0);
    let last = binary(function, out, BinaryOp::Subtract, count, one);
    let parity = binary(function, out, BinaryOp::BitAnd, last, one);
    let last_half = binary(function, out, BinaryOp::Divide, last, two);
    let count_half = binary(function, out, BinaryOp::Divide, count, two);
    let first_two = select(function, out, parity, last, last_half);
    let second_two = select(function, out, parity, count_half, count);
    let rem = binary(function, out, BinaryOp::Remainder, last, three);
    let cond0 = binary(function, out, BinaryOp::Equal, rem, zero);
    let cond1 = binary(function, out, BinaryOp::Equal, rem, one);
    let cond2 = binary(function, out, BinaryOp::Equal, rem, two);
    let first_div = binary(function, out, BinaryOp::Divide, first_two, three);
    let second_div = binary(function, out, BinaryOp::Divide, second_two, three);
    let third = binary(function, out, BinaryOp::Multiply, two, count);
    let third = binary(function, out, BinaryOp::Subtract, third, one);
    let third_div = binary(function, out, BinaryOp::Divide, third, three);
    let first = select(function, out, cond0, first_div, first_two);
    let second = select(function, out, cond2, second_div, second_two);
    let third = select(function, out, cond1, third_div, third);
    let product = binary(function, out, BinaryOp::Multiply, first, second);
    binary(function, out, BinaryOp::Multiply, product, third)
}

fn sum_x(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    count: MirVReg,
    start: MirVReg,
    triangular: MirVReg,
) -> MirVReg {
    let base = binary(function, out, BinaryOp::Multiply, count, start);
    binary(function, out, BinaryOp::Add, base, triangular)
}

fn sum_x_squared(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    count: MirVReg,
    start: MirVReg,
    triangular: MirVReg,
    squares: MirVReg,
) -> MirVReg {
    let two = constant(function, out, 2);
    let head = binary(function, out, BinaryOp::Multiply, count, start);
    let head = binary(function, out, BinaryOp::Multiply, head, start);
    let cross = binary(function, out, BinaryOp::Multiply, two, start);
    let cross = binary(function, out, BinaryOp::Multiply, cross, triangular);
    let mixed = binary(function, out, BinaryOp::Add, head, cross);
    binary(function, out, BinaryOp::Add, mixed, squares)
}

fn accumulate(
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
    shape: &Shape,
    count: MirVReg,
) -> MirVReg {
    let c0 = i64::try_from(shape.value.constant).unwrap_or(0);
    let c0 = constant(function, out, c0);
    let base = binary(function, out, BinaryOp::Multiply, c0, count);
    let triangular = sum_k(function, out, count);
    let linear_total = if shape.value.linear == 0 {
        base
    } else {
        let sx = sum_x(function, out, count, shape.index, triangular);
        let c1 = i64::try_from(shape.value.linear).unwrap_or(0);
        let c1 = constant(function, out, c1);
        let scaled = binary(function, out, BinaryOp::Multiply, c1, sx);
        binary(function, out, BinaryOp::Add, base, scaled)
    };
    if shape.value.quadratic == 0 {
        return linear_total;
    }
    let squares = sum_squares(function, out, count);
    let sx2 = sum_x_squared(function, out, count, shape.index, triangular, squares);
    let c2_value = i64::try_from(shape.value.quadratic).unwrap_or(0);
    let c2 = constant(function, out, c2_value);
    let quadratic_total = binary(function, out, BinaryOp::Multiply, c2, sx2);
    binary(function, out, BinaryOp::Add, linear_total, quadratic_total)
}

fn build_fast(function: &mut MirFunction, shape: &Shape, count: MirVReg) -> MirBlockId {
    let mut out = Vec::new();
    let total = accumulate(function, &mut out, shape, count);
    let op = if shape.subtract {
        BinaryOp::Subtract
    } else {
        BinaryOp::Add
    };
    let new_sum = binary(function, &mut out, op, shape.sum, total);
    let final_index = binary(function, &mut out, BinaryOp::Add, shape.index, count);
    out.push(MirInstr::Copy {
        dest: shape.sum,
        source: new_sum,
    });
    out.push(MirInstr::Copy {
        dest: shape.index,
        source: final_index,
    });
    let fast = MirBlockId::new(function.blocks.len());
    function.blocks.push(MirBlock {
        instrs: out,
        terminator: Some(MirTerminator::Goto(MirBlockId::new(shape.exit))),
    });
    fast
}

fn build_guard(
    function: &mut MirFunction,
    count: MirVReg,
    fallback: MirBlockId,
    fast: MirBlockId,
) -> MirBlockId {
    let mut out = Vec::new();
    let zero = constant(function, &mut out, 0);
    let limit = constant(function, &mut out, MAX_FAST_COUNT);
    let positive = binary(function, &mut out, BinaryOp::Greater, count, zero);
    let bounded = binary(function, &mut out, BinaryOp::LessEqual, count, limit);
    let guard = binary(function, &mut out, BinaryOp::LogicalAnd, positive, bounded);
    let block = MirBlockId::new(function.blocks.len());
    function.blocks.push(MirBlock {
        instrs: out,
        terminator: Some(MirTerminator::Branch {
            condition: guard,
            then_block: fast,
            else_block: fallback,
        }),
    });
    block
}

fn end_available(function: &MirFunction, shape: &Shape) -> bool {
    if function.params.contains(&shape.end) {
        return true;
    }
    function.blocks.get(shape.preheader).is_some_and(|block| {
        block
            .instrs
            .iter()
            .any(|instr| crate::opt::defined_vreg(instr) == Some(shape.end))
    })
}

fn header_const(
    function: &MirFunction,
    header: MirBlockId,
    reg: MirVReg,
) -> Option<MirConst> {
    function
        .blocks
        .get(header.index())?
        .instrs
        .iter()
        .find_map(|instr| match instr {
            MirInstr::Const { dest, value } if *dest == reg => Some(value.clone()),
            _ => None,
        })
}

pub fn apply(function: &mut MirFunction, shape: &Shape) -> bool {
    if shape.preheader >= function.blocks.len() || shape.exit >= function.blocks.len() {
        return false;
    }
    let Some(fallback) =
        function
            .blocks
            .get(shape.preheader)
            .and_then(|block| match block.terminator {
                Some(MirTerminator::Goto(target)) => Some(target),
                _ => None,
            })
    else {
        return false;
    };
    let mut out = Vec::new();
    let end = if end_available(function, shape) {
        shape.end
    } else {
        let Some(value) = header_const(function, fallback, shape.end) else {
            return false;
        };
        let dest = fresh_i64(function);
        out.push(MirInstr::Const { dest, value });
        dest
    };
    let one = constant(function, &mut out, 1);
    let diff = binary(
        function,
        &mut out,
        BinaryOp::Subtract,
        end,
        shape.index,
    );
    let count = if shape.inclusive {
        binary(function, &mut out, BinaryOp::Add, diff, one)
    } else {
        diff
    };
    let fast = build_fast(function, shape, count);
    let then_block = if shape.value.quadratic == 0 {
        fast
    } else {
        build_guard(function, count, fallback, fast)
    };
    let compare = if shape.inclusive {
        BinaryOp::LessEqual
    } else {
        BinaryOp::Less
    };
    let entry_condition = binary(function, &mut out, compare, shape.index, end);
    let Some(preheader) = function.blocks.get_mut(shape.preheader) else {
        return false;
    };
    preheader.instrs.extend(out);
    preheader.terminator = Some(MirTerminator::Branch {
        condition: entry_condition,
        then_block,
        else_block: MirBlockId::new(shape.exit),
    });
    true
}
