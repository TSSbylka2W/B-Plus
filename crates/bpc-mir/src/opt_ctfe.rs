use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt_cfg::remove_unreachable;
use crate::opt_ctfe_exec::{Base, State, canonical, execute_preheader, execute_strict, fresh_reg};
use crate::opt_stream_fusion_loops::{LoopInfo, analyze_loops, predecessors};
use crate::opt_stream_fusion_ops::{ValueFacts, ValueKey};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

const MAX_TRIP_COUNT: u64 = 256;
const MAX_FOLD_ROUNDS: usize = 8;

pub struct Plan {
    values: HashMap<MirVReg, u64>,
    mem: HashMap<(Base, i64), u8>,
    defined: HashSet<MirVReg>,
}

pub fn fold_constant_loops(function: &mut MirFunction) {
    for _ in 0..MAX_FOLD_ROUNDS {
        if !fold_once(function) {
            break;
        }
        remove_unreachable(function);
    }
}

fn fold_once(function: &mut MirFunction) -> bool {
    let facts = ValueFacts::build(function);
    let preds = predecessors(function);
    let loops = analyze_loops(function, &preds, &facts);
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    for info in loops {
        let Some(start) = constant_key(info.start_key, &facts) else {
            continue;
        };
        let Some(end) = constant_key(info.end_key, &facts) else {
            continue;
        };
        let Some(trip) = trip_count(info.op, start, end) else {
            continue;
        };
        if trip > MAX_TRIP_COUNT {
            continue;
        }
        let Some(plan) = simulate(function, &info, &types, start, trip) else {
            continue;
        };
        apply(function, &info, plan);
        return true;
    }
    false
}

fn constant_key(key: ValueKey, facts: &ValueFacts) -> Option<u64> {
    match key {
        ValueKey::Const(value) => Some(value),
        ValueKey::Reg(reg) => facts.constant(reg),
    }
}

fn trip_count(op: BinaryOp, start: u64, end: u64) -> Option<u64> {
    let start = start.cast_signed();
    let end = end.cast_signed();
    match op {
        BinaryOp::Less => Some(if end <= start { 0 } else { end.abs_diff(start) }),
        BinaryOp::LessEqual => Some(if end < start {
            0
        } else {
            end.abs_diff(start).checked_add(1)?
        }),
        _ => None,
    }
}

fn simulate(
    function: &MirFunction,
    info: &LoopInfo,
    types: &[Ty],
    start: u64,
    trip: u64,
) -> Option<Plan> {
    let mut state = State::default();
    let preheader = function.blocks.get(info.preheader)?;
    execute_preheader(&preheader.instrs, &mut state, types);
    if state.values.get(&info.index).copied() != Some(start) {
        return None;
    }
    for _ in 0..trip {
        for index in [info.header, info.body, info.latch] {
            let block = function.blocks.get(index)?;
            for instr in &block.instrs {
                execute_strict(instr, &mut state, types).ok()?;
            }
        }
    }
    let header = function.blocks.get(info.header)?;
    for instr in &header.instrs {
        execute_strict(instr, &mut state, types).ok()?;
    }
    let mut defined = HashSet::new();
    for index in [info.header, info.body, info.latch] {
        let block = function.blocks.get(index)?;
        for instr in &block.instrs {
            if let Some(dest) = crate::opt::defined_vreg(instr) {
                defined.insert(dest);
            }
        }
    }
    let outside_uses = uses_outside(function, &[info.header, info.body, info.latch]);
    let mut valued = HashSet::new();
    for reg in defined {
        if state.values.contains_key(&reg) {
            valued.insert(reg);
        } else if !state.addrs.contains_key(&reg) || outside_uses.contains(&reg) {
            return None;
        }
    }
    Some(Plan {
        values: state.values,
        mem: state.mem,
        defined: valued,
    })
}

fn uses_outside(function: &MirFunction, blocks: &[usize]) -> HashSet<MirVReg> {
    let mut uses = HashSet::new();
    for (index, block) in function.blocks.iter().enumerate() {
        if blocks.contains(&index) {
            continue;
        }
        for instr in &block.instrs {
            crate::opt_stream_fusion_ops::collect_uses(instr, &mut uses);
        }
        match block.terminator.as_ref() {
            Some(MirTerminator::Branch { condition, .. }) => {
                uses.insert(*condition);
            }
            Some(MirTerminator::Return(Some(value))) => {
                uses.insert(*value);
            }
            _ => {}
        }
    }
    uses
}

fn apply(function: &mut MirFunction, info: &LoopInfo, plan: Plan) {
    let mut instrs = Vec::new();
    let mut defined: Vec<MirVReg> = plan.defined.into_iter().collect();
    defined.sort_by_key(|reg| reg.index());
    for reg in defined {
        let Some(value) = plan.values.get(&reg).copied() else {
            continue;
        };
        let ty = function.vregs.get(reg.index()).map(|info| &info.ty);
        instrs.push(MirInstr::Const {
            dest: reg,
            value: MirConst::Int(canonical(value, ty)),
        });
    }
    let mut bytes: Vec<((Base, i64), u8)> = plan.mem.into_iter().collect();
    bytes.sort_by_key(|((base, disp), _)| (base_key(*base), *disp));
    for ((base, disp), byte) in bytes {
        let address = fresh_address(function, base, disp, &mut instrs);
        let value = fresh_reg(function, Ty::Int(IntKind::U8));
        instrs.push(MirInstr::Const {
            dest: value,
            value: MirConst::Int(u64::from(byte)),
        });
        instrs.push(MirInstr::Store {
            address,
            value,
            ty: Ty::Int(IntKind::U8),
        });
    }
    let preheader = &mut function.blocks[info.preheader];
    preheader.instrs.extend(instrs);
    preheader.terminator = Some(MirTerminator::Goto(MirBlockId::new(info.exit)));
}

fn base_key(base: Base) -> (u8, usize) {
    match base {
        Base::Slot(slot) => (0, slot.index()),
        Base::Global(global) => (1, global.index()),
    }
}

fn fresh_address(
    function: &mut MirFunction,
    base: Base,
    disp: i64,
    instrs: &mut Vec<MirInstr>,
) -> MirVReg {
    let addr_ty = Ty::Int(IntKind::U64);
    let address = fresh_reg(function, addr_ty);
    match base {
        Base::Slot(slot) => instrs.push(MirInstr::SlotAddr {
            dest: address,
            slot,
        }),
        Base::Global(global) => instrs.push(MirInstr::GlobalAddr {
            dest: address,
            global,
        }),
    }
    if disp == 0 {
        return address;
    }
    let shifted = fresh_reg(function, Ty::Int(IntKind::U64));
    instrs.push(MirInstr::Offset {
        dest: shifted,
        base: address,
        bytes: disp,
    });
    shifted
}
