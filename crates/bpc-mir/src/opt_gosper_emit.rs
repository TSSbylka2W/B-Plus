use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_gosper::{Shape, Update};
use crate::opt_gosper_build::{binary, build_final, build_guard, build_pow, constant};
use bpc_parser::ast::BinaryOp;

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
    let ratio = match shape.update {
        Update::Sum { ratio, .. } | Update::Affine { ratio, .. } => ratio,
    };
    let (out, count, entry_condition) = entry_math(function, shape);
    let base = function.blocks.len();
    let guard_id = MirBlockId::new(base);
    let final_id = MirBlockId::new(base + 1);
    let setup_id = MirBlockId::new(base + 2);
    let pow = (ratio != 1).then(|| build_pow(function, ratio, count, final_id));
    let final_block = build_final(
        function,
        shape,
        count,
        ratio,
        pow.as_ref().map(|block| block.result),
    );
    let fast = if ratio == 1 { final_id } else { setup_id };
    let guard_block = build_guard(function, shape, count, fast, fallback);
    let Some(preheader) = function.blocks.get_mut(shape.preheader) else {
        return false;
    };
    preheader.instrs.extend(out);
    preheader.terminator = Some(MirTerminator::Branch {
        condition: entry_condition,
        then_block: guard_id,
        else_block: MirBlockId::new(shape.exit),
    });
    function.blocks.push(guard_block);
    function.blocks.push(final_block);
    if let Some(pow) = pow {
        function.blocks.push(pow.setup);
        function.blocks.push(pow.cond);
        function.blocks.push(pow.body);
    }
    true
}

fn entry_math(function: &mut MirFunction, shape: &Shape) -> (Vec<MirInstr>, MirVReg, MirVReg) {
    let mut out = Vec::new();
    let one = constant(function, &mut out, 1);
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
    let compare = if shape.inclusive {
        BinaryOp::LessEqual
    } else {
        BinaryOp::Less
    };
    let entry_condition = binary(function, &mut out, compare, shape.index, shape.end);
    (out, count, entry_condition)
}
