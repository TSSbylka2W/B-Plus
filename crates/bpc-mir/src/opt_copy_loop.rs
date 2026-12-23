use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_stream_fusion_loops::predecessors;
use crate::opt_string_cfg::{instr_uses, term_uses};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

const MAX_BYTES: u64 = 1 << 20;
const MAX_ROUNDS: usize = 16;

struct CopyLoop {
    header: usize,
    exit: usize,
    source: MirVReg,
    dest: MirVReg,
    bytes: u64,
    hoist: Vec<MirInstr>,
}

struct BodyScan {
    load_dest: MirVReg,
    load_addr: MirVReg,
    store_addr: MirVReg,
    store_value: MirVReg,
    bases: HashMap<MirVReg, MirVReg>,
}
pub fn lower_copy_loops(function: &mut MirFunction) {
    for _ in 0..MAX_ROUNDS {
        let Some(plan) = find_loop(function) else {
            break;
        };
        apply(function, &plan);
        crate::opt_cfg::remove_unreachable(function);
    }
}
fn find_loop(function: &MirFunction) -> Option<CopyLoop> {
    let preds = predecessors(function);
    for (header, block) in function.blocks.iter().enumerate() {
        let Some(MirTerminator::Branch {
            condition,
            then_block,
            else_block,
        }) = block.terminator.as_ref()
        else {
            continue;
        };
        let body = then_block.index();
        let exit = else_block.index();
        if body == header || exit == header || body == exit {
            continue;
        }
        let count = block.instrs.len();
        if count < 2 {
            continue;
        }
        let MirInstr::Binary {
            dest: cond_dest,
            op: BinaryOp::Less,
            left: index,
            right: limit,
        } = &block.instrs[count - 1]
        else {
            continue;
        };
        if cond_dest != condition {
            continue;
        }
        let MirInstr::Const {
            dest: limit_dest,
            value: MirConst::Int(bytes),
        } = &block.instrs[count - 2]
        else {
            continue;
        };
        if limit_dest != limit || *bytes == 0 || *bytes > MAX_BYTES {
            continue;
        }
        if let Some(plan) = body_plan(function, header, body, exit, *index, *bytes, &preds) {
            return Some(plan);
        }
    }
    None
}
fn check_body_tail(block: &MirBlock, header: usize, index: MirVReg) -> Option<()> {
    let Some(MirTerminator::Goto(target)) = block.terminator.as_ref() else {
        return None;
    };
    if target.index() != header {
        return None;
    }
    let count = block.instrs.len();
    if count < 2 {
        return None;
    }
    let MirInstr::Binary {
        dest: idx_dest,
        op: BinaryOp::Add,
        left: idx_left,
        right: one,
    } = &block.instrs[count - 1]
    else {
        return None;
    };
    if *idx_dest != index || *idx_left != index {
        return None;
    }
    let MirInstr::Const {
        dest: one_dest,
        value: MirConst::Int(1),
    } = &block.instrs[count - 2]
    else {
        return None;
    };
    (one_dest == one).then_some(())
}
fn loop_definitions(header: &MirBlock, body: &MirBlock) -> HashSet<MirVReg> {
    let mut defs = HashSet::new();
    for instr in header.instrs.iter().chain(&body.instrs) {
        if let Some(dest) = defined_vreg(instr) {
            defs.insert(dest);
        }
    }
    defs
}
fn hoist_bases(
    body: &MirBlock,
    loop_defs: &HashSet<MirVReg>,
    bases: [MirVReg; 2],
) -> Option<Vec<MirInstr>> {
    let mut hoist = Vec::new();
    for base in bases {
        if !loop_defs.contains(&base) {
            continue;
        }
        let instr = body
            .instrs
            .iter()
            .find(|instr| matches!(instr, MirInstr::SlotAddr { dest, .. } if *dest == base))?;
        hoist.push(instr.clone());
    }
    Some(hoist)
}
fn validate_preheader(
    function: &MirFunction,
    header: usize,
    body: usize,
    exit: usize,
    index: MirVReg,
    preds: &[Vec<usize>],
) -> Option<usize> {
    let header_preds = preds.get(header)?;
    if header_preds.len() != 2 || !header_preds.contains(&body) {
        return None;
    }
    let preheader = *header_preds.iter().find(|pred| **pred != body)?;
    if preheader == header || preheader == body || preheader == exit {
        return None;
    }
    let pre_block = function.blocks.get(preheader)?;
    if !matches!(pre_block.terminator, Some(MirTerminator::Goto(target)) if target.index() == header)
    {
        return None;
    }
    let last = pre_block.instrs.last()?;
    if !matches!(last, MirInstr::Const { dest, value: MirConst::Int(0) } if *dest == index) {
        return None;
    }
    if preds.get(body).is_some_and(|list| list.len() != 1) {
        return None;
    }
    Some(preheader)
}
fn ensure_no_external_uses(
    function: &MirFunction,
    header: usize,
    body: usize,
    index: MirVReg,
    loop_defs: &HashSet<MirVReg>,
) -> Option<()> {
    for (block_index, block) in function.blocks.iter().enumerate() {
        if block_index == header || block_index == body {
            continue;
        }
        for instr in &block.instrs {
            if instr_uses(instr)
                .into_iter()
                .any(|used| used == index || loop_defs.contains(&used))
            {
                return None;
            }
        }
        if term_uses(block.terminator.as_ref())
            .into_iter()
            .any(|used| used == index || loop_defs.contains(&used))
        {
            return None;
        }
    }
    Some(())
}
fn body_plan(
    function: &MirFunction,
    header: usize,
    body: usize,
    exit: usize,
    index: MirVReg,
    bytes: u64,
    preds: &[Vec<usize>],
) -> Option<CopyLoop> {
    let body_block = function.blocks.get(body)?;
    check_body_tail(body_block, header, index)?;
    let count = body_block.instrs.len();
    let scan = scan_body(&body_block.instrs[..count - 2], index)?;
    if scan.load_dest != scan.store_value {
        return None;
    }
    let source = *scan.bases.get(&scan.load_addr)?;
    let dest = *scan.bases.get(&scan.store_addr)?;
    if source == dest || source == index || dest == index {
        return None;
    }
    let header_block = function.blocks.get(header)?;
    let loop_defs = loop_definitions(header_block, body_block);
    let hoist = hoist_bases(body_block, &loop_defs, [source, dest])?;
    validate_preheader(function, header, body, exit, index, preds)?;
    ensure_no_external_uses(function, header, body, index, &loop_defs)?;
    Some(CopyLoop {
        header,
        exit,
        source,
        dest,
        bytes,
        hoist,
    })
}
fn scan_body(instrs: &[MirInstr], index: MirVReg) -> Option<BodyScan> {
    let mut load: Option<(MirVReg, MirVReg)> = None;
    let mut store: Option<(MirVReg, MirVReg)> = None;
    let mut bases: HashMap<MirVReg, MirVReg> = HashMap::new();
    for instr in instrs {
        match instr {
            MirInstr::SlotAddr { .. } | MirInstr::Copy { .. } | MirInstr::Cast { .. } => {}
            MirInstr::Index {
                dest,
                base,
                index: idx,
                scale,
            } => {
                if *idx != index || *scale != 1 {
                    return None;
                }
                bases.insert(*dest, *base);
            }
            MirInstr::Load { dest, address, ty } => {
                if load.is_some() || *ty != Ty::Int(IntKind::U8) {
                    return None;
                }
                load = Some((*dest, *address));
            }
            MirInstr::Store { address, value, ty } => {
                if store.is_some() || *ty != Ty::Int(IntKind::U8) {
                    return None;
                }
                store = Some((*address, *value));
            }
            _ => return None,
        }
    }
    let (load_dest, load_addr) = load?;
    let (store_addr, store_value) = store?;
    for instr in instrs {
        if matches!(instr, MirInstr::Store { value, .. } if *value == load_dest) {
            continue;
        }
        if instr_uses(instr).contains(&load_dest) {
            return None;
        }
    }
    Some(BodyScan {
        load_dest,
        load_addr,
        store_addr,
        store_value,
        bases,
    })
}
fn apply(function: &mut MirFunction, plan: &CopyLoop) {
    let header = &mut function.blocks[plan.header];
    let keep = header.instrs.len().saturating_sub(2);
    header.instrs.truncate(keep);
    header.instrs.extend(plan.hoist.iter().cloned());
    header.instrs.push(MirInstr::MemCopy {
        dest: plan.dest,
        source: plan.source,
        bytes: plan.bytes,
    });
    header.terminator = Some(MirTerminator::Goto(MirBlockId::new(plan.exit)));
}
