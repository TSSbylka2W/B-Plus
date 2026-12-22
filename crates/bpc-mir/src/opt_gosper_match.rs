use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_gosper::Update;
use crate::opt_stream_fusion_ops::ValueFacts;
use bpc_parser::ast::BinaryOp;

fn const_i64(facts: &ValueFacts, reg: MirVReg) -> Option<i64> {
    Some(facts.constant(reg)?.cast_signed())
}

pub fn match_sum(
    function: &MirFunction,
    instrs: &[&MirInstr],
    accum_position: usize,
    step_position: usize,
    accum: MirVReg,
    term: MirVReg,
    facts: &ValueFacts,
) -> Option<(Update, usize)> {
    if term == accum
        || !crate::opt_closed_form_body::is_i64(function, term)
        || facts.constant(term).is_some()
    {
        return None;
    }
    let mut found = None;
    for (position, instr) in instrs.iter().enumerate() {
        let MirInstr::Binary {
            dest,
            op: BinaryOp::Multiply,
            left,
            right,
        } = instr
        else {
            continue;
        };
        if *dest != term || position == accum_position || position == step_position {
            continue;
        }
        let ratio = if *left == term {
            const_i64(facts, *right)?
        } else if *right == term {
            const_i64(facts, *left)?
        } else {
            continue;
        };
        if found.is_some() {
            return None;
        }
        found = Some((position, ratio));
    }
    let (position, ratio) = found?;
    let shift = if position < accum_position { ratio } else { 1 };
    Some((Update::Sum { term, shift, ratio }, position))
}

pub fn match_affine_direct(
    instrs: &[&MirInstr],
    accum_position: usize,
    step_position: usize,
    x: MirVReg,
    other: MirVReg,
    facts: &ValueFacts,
) -> Option<(Update, usize)> {
    if other != x {
        return None;
    }
    let MirInstr::Binary {
        op, left, right, ..
    } = *instrs.get(accum_position)?
    else {
        return None;
    };
    let _ = step_position;
    let add = if *op == BinaryOp::Add && *left == x {
        const_i64(facts, *right)?
    } else if *op == BinaryOp::Add && *right == x {
        const_i64(facts, *left)?
    } else if *op == BinaryOp::Subtract && *left == x {
        const_i64(facts, *right)?.checked_neg()?
    } else {
        return None;
    };
    Some((Update::Affine { ratio: 1, add }, accum_position))
}

pub fn match_affine_chain(
    function: &MirFunction,
    instrs: &[&MirInstr],
    facts: &ValueFacts,
    step_position: usize,
) -> Option<(Update, MirVReg, Vec<usize>)> {
    let mut binary: Vec<(usize, &MirInstr)> = instrs
        .iter()
        .enumerate()
        .filter(|(position, _)| *position != step_position)
        .filter(|(_, instr)| matches!(instr, MirInstr::Binary { .. }))
        .map(|(position, instr)| (position, *instr))
        .collect();
    if binary.len() != 2 {
        return None;
    }
    binary.sort_by_key(|(position, _)| *position);
    let (mul_position, mul_instr) = binary[0];
    let (add_position, add_instr) = binary[1];
    let MirInstr::Binary {
        dest: temp,
        op: BinaryOp::Multiply,
        left: mul_left,
        right: mul_right,
    } = mul_instr
    else {
        return None;
    };
    let (x, ratio) = if let Some(ratio) = const_i64(facts, *mul_right) {
        (*mul_left, ratio)
    } else {
        let ratio = const_i64(facts, *mul_left)?;
        (*mul_right, ratio)
    };
    let MirInstr::Binary {
        dest,
        op: add_op,
        left,
        right,
    } = add_instr
    else {
        return None;
    };
    if *dest != x || *temp == x {
        return None;
    }
    let add = if *add_op == BinaryOp::Add && *left == *temp {
        const_i64(facts, *right)?
    } else if *add_op == BinaryOp::Add && *right == *temp {
        const_i64(facts, *left)?
    } else if *add_op == BinaryOp::Subtract && *left == *temp {
        const_i64(facts, *right)?.checked_neg()?
    } else {
        return None;
    };
    if !crate::opt_closed_form_body::is_i64(function, x) {
        return None;
    }
    Some((
        Update::Affine { ratio, add },
        x,
        vec![mul_position, add_position],
    ))
}

pub fn ensure_only_allowed(instrs: &[&MirInstr], skip: &[usize]) -> Option<()> {
    for (position, instr) in instrs.iter().enumerate() {
        if skip.contains(&position) {
            continue;
        }
        match instr {
            MirInstr::Const { .. } | MirInstr::Copy { .. } => {}
            _ => return None,
        }
    }
    Some(())
}
