use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_gosper::{BOUND, Shape, Update};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn fresh_i64(function: &mut MirFunction) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty: Ty::Int(IntKind::I64),
        unique: false,
        disjoint: false,
    });
    id
}

pub fn constant(function: &mut MirFunction, out: &mut Vec<MirInstr>, value: i64) -> MirVReg {
    let dest = fresh_i64(function);
    out.push(MirInstr::Const {
        dest,
        value: MirConst::Int(value.cast_unsigned()),
    });
    dest
}

pub fn binary(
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

fn copy(function: &mut MirFunction, out: &mut Vec<MirInstr>, source: MirVReg) -> MirVReg {
    let dest = fresh_i64(function);
    out.push(MirInstr::Copy { dest, source });
    dest
}

pub struct Pow {
    pub setup: MirBlock,
    pub cond: MirBlock,
    pub body: MirBlock,
    pub result: MirVReg,
}

pub fn build_pow(
    function: &mut MirFunction,
    ratio: i64,
    count: MirVReg,
    final_id: MirBlockId,
) -> Pow {
    let cond_id = MirBlockId::new(function.blocks.len() + 3);
    let body_id = MirBlockId::new(function.blocks.len() + 4);
    let mut setup_instrs = Vec::new();
    let result = constant(function, &mut setup_instrs, 1);
    let base = constant(function, &mut setup_instrs, ratio);
    let exp = copy(function, &mut setup_instrs, count);
    let setup = MirBlock {
        instrs: setup_instrs,
        terminator: Some(MirTerminator::Goto(cond_id)),
    };
    let mut cond_instrs = Vec::new();
    let zero = constant(function, &mut cond_instrs, 0);
    let again = binary(function, &mut cond_instrs, BinaryOp::Greater, exp, zero);
    let cond = MirBlock {
        instrs: cond_instrs,
        terminator: Some(MirTerminator::Branch {
            condition: again,
            then_block: body_id,
            else_block: final_id,
        }),
    };
    let mut body_instrs = Vec::new();
    let one = constant(function, &mut body_instrs, 1);
    let bit = binary(function, &mut body_instrs, BinaryOp::BitAnd, exp, one);
    let factor = select(function, &mut body_instrs, bit, base, one);
    let product = binary(
        function,
        &mut body_instrs,
        BinaryOp::Multiply,
        result,
        factor,
    );
    body_instrs.push(MirInstr::Copy {
        dest: result,
        source: product,
    });
    let squared = binary(function, &mut body_instrs, BinaryOp::Multiply, base, base);
    body_instrs.push(MirInstr::Copy {
        dest: base,
        source: squared,
    });
    let shift = constant(function, &mut body_instrs, 1);
    let next_exp = binary(function, &mut body_instrs, BinaryOp::ShiftRight, exp, shift);
    body_instrs.push(MirInstr::Copy {
        dest: exp,
        source: next_exp,
    });
    let body = MirBlock {
        instrs: body_instrs,
        terminator: Some(MirTerminator::Goto(cond_id)),
    };
    Pow {
        setup,
        cond,
        body,
        result,
    }
}

pub fn build_final(
    function: &mut MirFunction,
    shape: &Shape,
    count: MirVReg,
    ratio: i64,
    power: Option<MirVReg>,
) -> MirBlock {
    let mut out = Vec::new();
    let new_acc = match shape.update {
        Update::Sum { term, shift, .. } => {
            let factor = if ratio == 1 {
                count
            } else {
                let one = constant(function, &mut out, 1);
                let rn = power.unwrap_or(one);
                let numer = binary(function, &mut out, BinaryOp::Subtract, rn, one);
                let denom = constant(function, &mut out, ratio - 1);
                binary(function, &mut out, BinaryOp::Divide, numer, denom)
            };
            let base = if shift == 1 {
                term
            } else {
                let scale = constant(function, &mut out, shift);
                binary(function, &mut out, BinaryOp::Multiply, term, scale)
            };
            let total = binary(function, &mut out, BinaryOp::Multiply, base, factor);
            let op = if shape.subtract {
                BinaryOp::Subtract
            } else {
                BinaryOp::Add
            };
            binary(function, &mut out, op, shape.accum, total)
        }
        Update::Affine { add, .. } => {
            if ratio == 1 {
                if add == 0 {
                    shape.accum
                } else {
                    let step = constant(function, &mut out, add);
                    let delta = binary(function, &mut out, BinaryOp::Multiply, step, count);
                    binary(function, &mut out, BinaryOp::Add, shape.accum, delta)
                }
            } else {
                let one = constant(function, &mut out, 1);
                let rn = power.unwrap_or(one);
                let powered = binary(function, &mut out, BinaryOp::Multiply, shape.accum, rn);
                if add == 0 {
                    powered
                } else {
                    let numer = binary(function, &mut out, BinaryOp::Subtract, rn, one);
                    let denom = constant(function, &mut out, ratio - 1);
                    let factor = binary(function, &mut out, BinaryOp::Divide, numer, denom);
                    let step = constant(function, &mut out, add);
                    let added = binary(function, &mut out, BinaryOp::Multiply, step, factor);
                    binary(function, &mut out, BinaryOp::Add, powered, added)
                }
            }
        }
    };
    let new_index = binary(function, &mut out, BinaryOp::Add, shape.index, count);
    if !(matches!(shape.update, Update::Affine { ratio: 1, add: 0 })) {
        out.push(MirInstr::Copy {
            dest: shape.accum,
            source: new_acc,
        });
    }
    out.push(MirInstr::Copy {
        dest: shape.index,
        source: new_index,
    });
    MirBlock {
        instrs: out,
        terminator: Some(MirTerminator::Goto(MirBlockId::new(shape.exit))),
    }
}

pub fn build_guard(
    function: &mut MirFunction,
    shape: &Shape,
    count: MirVReg,
    fast: MirBlockId,
    fallback: MirBlockId,
) -> MirBlock {
    let mut guard_instrs = Vec::new();
    let low = constant(function, &mut guard_instrs, -BOUND);
    let high = constant(function, &mut guard_instrs, BOUND);
    let init = shape.guard_reg();
    let upper = binary(function, &mut guard_instrs, BinaryOp::LessEqual, init, high);
    let lower = binary(
        function,
        &mut guard_instrs,
        BinaryOp::GreaterEqual,
        init,
        low,
    );
    let ranged = binary(
        function,
        &mut guard_instrs,
        BinaryOp::LogicalAnd,
        lower,
        upper,
    );
    let limit = constant(function, &mut guard_instrs, shape.max_count);
    let bounded = binary(
        function,
        &mut guard_instrs,
        BinaryOp::LessEqual,
        count,
        limit,
    );
    let guard = binary(
        function,
        &mut guard_instrs,
        BinaryOp::LogicalAnd,
        ranged,
        bounded,
    );
    MirBlock {
        instrs: guard_instrs,
        terminator: Some(MirTerminator::Branch {
            condition: guard,
            then_block: fast,
            else_block: fallback,
        }),
    }
}
