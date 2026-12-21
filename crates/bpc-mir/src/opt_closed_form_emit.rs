use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_closed_form::Shape;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn fresh_i64(function: &mut MirFunction) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty: Ty::Int(IntKind::I64),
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

pub fn apply(function: &mut MirFunction, shape: &Shape) -> bool {
    if shape.preheader >= function.blocks.len() || shape.exit >= function.blocks.len() {
        return false;
    }
    let mut out = Vec::new();
    let one = constant(function, &mut out, 1);
    let two = constant(function, &mut out, 2);
    let diff = binary(
        function,
        &mut out,
        BinaryOp::Subtract,
        shape.end,
        shape.index,
    );
    let count = if shape.inclusive {
        binary(function, &mut out, BinaryOp::Add, diff, one)
    } else {
        diff
    };
    let slope_value = i64::try_from(shape.value.slope).unwrap_or(0);
    let offset_value = i64::try_from(shape.value.offset).unwrap_or(0);
    let slope = constant(function, &mut out, slope_value);
    let offset = constant(function, &mut out, offset_value);
    let step = constant(function, &mut out, shape.step);
    let base_start = binary(function, &mut out, BinaryOp::Multiply, slope, shape.index);
    let base = binary(function, &mut out, BinaryOp::Add, base_start, offset);
    let count_base = binary(function, &mut out, BinaryOp::Multiply, count, base);
    let count_minus_one = binary(function, &mut out, BinaryOp::Subtract, count, one);
    let half_even = binary(function, &mut out, BinaryOp::Divide, count, two);
    let even_product = binary(
        function,
        &mut out,
        BinaryOp::Multiply,
        half_even,
        count_minus_one,
    );
    let half_odd = binary(function, &mut out, BinaryOp::Divide, count_minus_one, two);
    let odd_product = binary(function, &mut out, BinaryOp::Multiply, count, half_odd);
    let parity = binary(function, &mut out, BinaryOp::BitAnd, count, one);
    let triangular = fresh_i64(function);
    out.push(MirInstr::Select {
        dest: triangular,
        condition: parity,
        then_value: odd_product,
        else_value: even_product,
    });
    let slope_step = binary(function, &mut out, BinaryOp::Multiply, slope, step);
    let term = binary(
        function,
        &mut out,
        BinaryOp::Multiply,
        slope_step,
        triangular,
    );
    let total = binary(function, &mut out, BinaryOp::Add, count_base, term);
    let op = if shape.subtract {
        BinaryOp::Subtract
    } else {
        BinaryOp::Add
    };
    let new_sum = binary(function, &mut out, op, shape.sum, total);
    let step_count = binary(function, &mut out, BinaryOp::Multiply, count, step);
    let final_index = binary(function, &mut out, BinaryOp::Add, shape.index, step_count);
    out.push(MirInstr::Copy {
        dest: shape.sum,
        source: new_sum,
    });
    out.push(MirInstr::Copy {
        dest: shape.index,
        source: final_index,
    });
    let branch_cond = fresh_i64(function);
    let compare = if shape.inclusive {
        BinaryOp::LessEqual
    } else {
        BinaryOp::Less
    };
    let fast = MirBlockId::new(function.blocks.len());
    function.blocks.push(MirBlock {
        instrs: out,
        terminator: Some(MirTerminator::Goto(MirBlockId::new(shape.exit))),
    });
    let Some(preheader) = function.blocks.get_mut(shape.preheader) else {
        return false;
    };
    if !matches!(preheader.terminator, Some(MirTerminator::Goto(_))) {
        return false;
    }
    preheader.instrs.push(MirInstr::Binary {
        dest: branch_cond,
        op: compare,
        left: shape.index,
        right: shape.end,
    });
    preheader.terminator = Some(MirTerminator::Branch {
        condition: branch_cond,
        then_block: fast,
        else_block: MirBlockId::new(shape.exit),
    });
    true
}
