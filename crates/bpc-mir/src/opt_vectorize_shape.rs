use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirTerminator};
use crate::opt_stream_fusion_loops::predecessors;
use crate::opt_stream_fusion_ops::{ValueFacts, instr_dest};
use crate::opt_vectorize_state::LoopShape;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub fn parse_shape(
    function: &MirFunction,
    nodes: &[usize],
    preheader: usize,
) -> Result<LoopShape, &'static str> {
    let [first, second] = nodes else {
        return Err("shape");
    };
    let preheader_block = function.blocks.get(preheader).ok_or("shape")?;
    let Some(MirTerminator::Goto(header_id)) = preheader_block.terminator.as_ref() else {
        return Err("shape");
    };
    let header = header_id.index();
    let body = if *first == header {
        *second
    } else if *second == header {
        *first
    } else {
        return Err("shape");
    };
    if header == body || header == preheader || body == preheader {
        return Err("shape");
    }
    let Some(MirTerminator::Branch {
        then_block,
        else_block,
        ..
    }) = function
        .blocks
        .get(header)
        .and_then(|block| block.terminator.as_ref())
    else {
        return Err("shape");
    };
    if then_block.index() != body {
        return Err("shape");
    }
    let exit = else_block.index();
    if exit == header || exit == body || exit == preheader {
        return Err("shape");
    }
    if !matches!(
        function
            .blocks
            .get(body)
            .and_then(|block| block.terminator.as_ref()),
        Some(MirTerminator::Goto(target)) if target.index() == header
    ) {
        return Err("shape");
    }
    let preds = predecessors(function);
    let header_preds = preds.get(header).map_or(&[][..], Vec::as_slice);
    if header_preds.len() != 2
        || !header_preds.contains(&preheader)
        || !header_preds.contains(&body)
    {
        return Err("shape");
    }
    if preds.get(body).map(Vec::as_slice) != Some(&[header][..]) {
        return Err("shape");
    }
    let shape = parse_header(function, header, body, preheader)?;
    let facts = ValueFacts::build(function);
    parse_body(function, shape, &facts)
}

fn parse_header(
    function: &MirFunction,
    header: usize,
    body: usize,
    preheader: usize,
) -> Result<LoopShape, &'static str> {
    let block = function.blocks.get(header).ok_or("shape")?;
    let Some(MirTerminator::Branch { condition, .. }) = block.terminator.as_ref() else {
        return Err("shape");
    };
    let mut found = None;
    let mut condition_defs = 0_usize;
    for (position, instr) in block.instrs.iter().enumerate() {
        if instr_dest(instr) == Some(*condition) {
            condition_defs = condition_defs.saturating_add(1);
            if let MirInstr::Binary {
                op, left, right, ..
            } = instr
            {
                if !matches!(op, BinaryOp::Less | BinaryOp::LessEqual) || found.is_some() {
                    return Err("shape");
                }
                found = Some((*op, *left, *right, position));
            }
        }
    }
    if condition_defs != 1 {
        return Err("shape");
    }
    let Some((op, index, bound, compare_pos)) = found else {
        return Err("shape");
    };
    if !is_i64(function, index) || !is_i64(function, bound) {
        return Err("shape");
    }
    Ok(LoopShape {
        preheader,
        header,
        body,
        index,
        bound,
        inclusive: op == BinaryOp::LessEqual,
        compare_pos,
        stride_pos: 0,
    })
}

fn parse_body(
    function: &MirFunction,
    mut shape: LoopShape,
    facts: &ValueFacts,
) -> Result<LoopShape, &'static str> {
    let block = function.blocks.get(shape.body).ok_or("shape")?;
    for instr in &block.instrs {
        if matches!(instr, MirInstr::Call { .. }) {
            return Err("Call");
        }
    }
    let mut positions = Vec::new();
    for (position, instr) in block.instrs.iter().enumerate() {
        if instr_dest(instr) == Some(shape.index) {
            positions.push(position);
        }
    }
    let [stride_pos] = positions.as_slice() else {
        return Err("unknown_stride");
    };
    let instr = block.instrs.get(*stride_pos).ok_or("unknown_stride")?;
    let is_stride = match instr {
        MirInstr::Binary {
            op: BinaryOp::Add,
            left,
            right,
            ..
        } => {
            (*left == shape.index && facts.constant(*right) == Some(1))
                || (*right == shape.index && facts.constant(*left) == Some(1))
        }
        _ => false,
    };
    if !is_stride {
        return Err("unknown_stride");
    }
    shape.stride_pos = *stride_pos;
    Ok(shape)
}

fn is_i64(function: &MirFunction, reg: MirVReg) -> bool {
    matches!(
        function.vregs.get(reg.index()).map(|info| &info.ty),
        Some(Ty::Int(IntKind::I64))
    )
}
