use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_monoid_clone::clone_instruction;
use crate::opt_monoid_rules::instruction_dest;
use crate::opt_monoid_scan::{Accumulator, MonoidLoop};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

fn fresh_reg(function: &mut MirFunction, ty: Ty) -> MirVReg {
    let id = MirVReg::new(function.vregs.len());
    function.vregs.push(MirVRegInfo {
        ty,
        unique: false,
        disjoint: false,
    });
    id
}

fn fresh_i64(function: &mut MirFunction) -> MirVReg {
    fresh_reg(function, Ty::Int(IntKind::I64))
}

fn fresh_bool(function: &mut MirFunction) -> MirVReg {
    fresh_reg(function, Ty::Bool)
}

fn push_const(out: &mut Vec<MirInstr>, dest: MirVReg, value: u64) {
    out.push(MirInstr::Const {
        dest,
        value: MirConst::Int(value),
    });
}

fn push_binary(
    out: &mut Vec<MirInstr>,
    dest: MirVReg,
    op: BinaryOp,
    left: MirVReg,
    right: MirVReg,
) {
    out.push(MirInstr::Binary {
        dest,
        op,
        left,
        right,
    });
}

pub fn split_loop(function: &mut MirFunction, info: &MonoidLoop) -> bool {
    if info.header >= function.blocks.len()
        || info.preheader >= function.blocks.len()
        || info.body >= function.blocks.len()
        || info.exit >= function.blocks.len()
    {
        return false;
    }
    let body_instrs = function.blocks[info.body].instrs.clone();
    let moved_end = match info.end_definition {
        Some(position) => {
            let Some(header) = function.blocks.get_mut(info.header) else {
                return false;
            };
            if position >= header.instrs.len() {
                return false;
            }
            Some(header.instrs.remove(position))
        }
        None => None,
    };
    let (accumulator_lanes, init_instrs) = allocate_lanes(function, &info.accumulators);
    let wide_body_instrs = build_wide_body(function, info, &body_instrs, &accumulator_lanes);
    let (wide_header_instrs, guard) = build_wide_header(function, info);
    let merge_instrs = build_merge(&accumulator_lanes);
    let wide_header = MirBlockId::new(function.blocks.len());
    let wide_body = MirBlockId::new(function.blocks.len() + 1);
    let merge = MirBlockId::new(function.blocks.len() + 2);
    function.blocks.push(MirBlock {
        instrs: wide_header_instrs,
        terminator: Some(MirTerminator::Branch {
            condition: guard,
            then_block: wide_body,
            else_block: MirBlockId::new(info.header),
        }),
    });
    function.blocks.push(MirBlock {
        instrs: wide_body_instrs,
        terminator: Some(MirTerminator::Goto(wide_header)),
    });
    function.blocks.push(MirBlock {
        instrs: merge_instrs,
        terminator: Some(MirTerminator::Goto(MirBlockId::new(info.exit))),
    });
    let Some(preheader) = function.blocks.get_mut(info.preheader) else {
        return false;
    };
    if let Some(instr) = moved_end {
        preheader.instrs.push(instr);
    }
    preheader.instrs.extend(init_instrs);
    preheader.terminator = Some(MirTerminator::Goto(wide_header));
    let Some(header) = function.blocks.get_mut(info.header) else {
        return false;
    };
    if let Some(MirTerminator::Branch { else_block, .. }) = header.terminator.as_mut() {
        *else_block = merge;
        return true;
    }
    false
}

fn allocate_lanes(
    function: &mut MirFunction,
    accumulators: &[Accumulator],
) -> (Vec<(Accumulator, [MirVReg; 4])>, Vec<MirInstr>) {
    let mut lanes = Vec::new();
    let mut init = Vec::new();
    for acc in accumulators {
        let mut regs = [acc.reg; 4];
        for slot in regs.iter_mut().skip(1) {
            let reg = fresh_i64(function);
            *slot = reg;
            push_const(&mut init, reg, acc.identity);
        }
        lanes.push((*acc, regs));
    }
    (lanes, init)
}

fn build_merge(lanes: &[(Accumulator, [MirVReg; 4])]) -> Vec<MirInstr> {
    let mut out = Vec::new();
    for (acc, regs) in lanes {
        for reg in regs.iter().skip(1) {
            push_binary(&mut out, acc.reg, acc.op, acc.reg, *reg);
        }
    }
    out
}

fn build_wide_header(function: &mut MirFunction, info: &MonoidLoop) -> (Vec<MirInstr>, MirVReg) {
    let mut out = Vec::new();
    let three = fresh_i64(function);
    push_const(&mut out, three, 3);
    let plus = fresh_i64(function);
    push_binary(&mut out, plus, BinaryOp::Add, info.index, three);
    let compare = fresh_bool(function);
    push_binary(&mut out, compare, info.compare_op, plus, info.end);
    let no_wrap = fresh_bool(function);
    push_binary(&mut out, no_wrap, BinaryOp::Greater, plus, info.index);
    let guard = fresh_bool(function);
    push_binary(&mut out, guard, BinaryOp::LogicalAnd, no_wrap, compare);
    (out, guard)
}

fn skipped_positions(info: &MonoidLoop, body_instrs: &[MirInstr]) -> Vec<usize> {
    let mut skipped = vec![info.update_index_position];
    for instr in body_instrs {
        if let Some(dest) = instruction_dest(instr)
            && info.inductions.contains(&dest)
            && let Some(position) = body_instrs
                .iter()
                .position(|candidate| instruction_dest(candidate) == Some(dest))
        {
            skipped.push(position);
        }
    }
    skipped
}

fn offset_lanes(
    function: &mut MirFunction,
    base: MirVReg,
    one: MirVReg,
    out: &mut Vec<MirInstr>,
) -> [MirVReg; 4] {
    let mut lanes = [base; 4];
    for lane in 1..4 {
        let reg = fresh_i64(function);
        push_binary(out, reg, BinaryOp::Add, lanes[lane - 1], one);
        lanes[lane] = reg;
    }
    lanes
}

fn build_wide_body(
    function: &mut MirFunction,
    info: &MonoidLoop,
    body_instrs: &[MirInstr],
    accumulator_lanes: &[(Accumulator, [MirVReg; 4])],
) -> Vec<MirInstr> {
    let mut out = Vec::new();
    let one = fresh_i64(function);
    push_const(&mut out, one, 1);
    let index_lanes = offset_lanes(function, info.index, one, &mut out);
    let mut induction_lanes: Vec<(MirVReg, [MirVReg; 4])> = Vec::new();
    for &induction in &info.inductions {
        let lanes = offset_lanes(function, induction, one, &mut out);
        induction_lanes.push((induction, lanes));
    }
    let skipped = skipped_positions(info, body_instrs);
    let accumulator_regs: Vec<MirVReg> = accumulator_lanes.iter().map(|(acc, _)| acc.reg).collect();
    let mut temporaries = Vec::new();
    for instr in body_instrs {
        if let Some(dest) = instruction_dest(instr)
            && dest != info.index
            && !info.inductions.contains(&dest)
            && !accumulator_regs.contains(&dest)
            && !temporaries.contains(&dest)
        {
            temporaries.push(dest);
        }
    }
    for lane in 0..4 {
        let mut map: Vec<(MirVReg, MirVReg)> = vec![(info.index, index_lanes[lane])];
        for (original, lanes) in &induction_lanes {
            map.push((*original, lanes[lane]));
        }
        for (acc, lanes) in accumulator_lanes {
            map.push((acc.reg, lanes[lane]));
        }
        for &temporary in &temporaries {
            let ty = function
                .vregs
                .get(temporary.index())
                .map_or(Ty::Int(IntKind::I64), |item| item.ty.clone());
            let fresh = fresh_reg(function, ty);
            map.push((temporary, fresh));
        }
        for (position, instr) in body_instrs.iter().enumerate() {
            if skipped.contains(&position) {
                continue;
            }
            out.push(clone_instruction(instr, &map));
        }
    }
    let four = fresh_i64(function);
    push_const(&mut out, four, 4);
    push_binary(&mut out, info.index, BinaryOp::Add, info.index, four);
    for &induction in &info.inductions {
        push_binary(&mut out, induction, BinaryOp::Add, induction, four);
    }
    out
}
