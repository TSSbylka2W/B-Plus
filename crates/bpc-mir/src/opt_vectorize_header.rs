use crate::ids::MirSlotId;
use crate::ir::{MirFunction, MirInstr};
use crate::opt_inline::resolve_functions;
use crate::opt_memory_pack_addr::AddrInfo;
use crate::opt_stream_fusion_ops::{ValueFacts, instr_dest, movable_setup};
use crate::opt_vectorize_emit::{fresh_vreg, read_operands};
use crate::opt_vectorize_state::{HeaderPlan, LoopShape, MemoryEffects};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

struct HeaderScan {
    header_read: HashSet<MirSlotId>,
    header_written: HashSet<MirSlotId>,
    external_pointer_read: bool,
}

struct HeaderDefs<'a> {
    header: &'a HashSet<crate::ids::MirVReg>,
    body: &'a HashSet<crate::ids::MirVReg>,
}

pub fn plan_header(
    function: &mut MirFunction,
    shape: &LoopShape,
    facts: &ValueFacts,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    addrinfo: &AddrInfo,
    effects: &MemoryEffects,
) -> Result<HeaderPlan, &'static str> {
    if shape.bound == shape.index {
        return Err("bound_varying");
    }
    let header_instrs: Vec<MirInstr> = function
        .blocks
        .get(shape.header)
        .map_or_else(Vec::new, |block| block.instrs.clone());
    let body_defs: HashSet<_> = function
        .blocks
        .get(shape.body)
        .map_or_else(HashSet::new, |block| {
            block.instrs.iter().filter_map(instr_dest).collect()
        });
    let header_defined: HashSet<_> = header_instrs.iter().filter_map(instr_dest).collect();
    if body_defs.contains(&shape.bound) {
        return Err("bound_varying");
    }
    let condition = header_condition(function, shape)?;
    let defs = HeaderDefs {
        header: &header_defined,
        body: &body_defs,
    };
    let scan = validate_header(function, shape, facts, builtins, addrinfo, condition, &defs)?;
    validate_effects(&scan, effects)?;
    allocate_plan(function, shape, &header_instrs, header_defined)
}

fn header_condition(
    function: &MirFunction,
    shape: &LoopShape,
) -> Result<crate::ids::MirVReg, &'static str> {
    let block = function.blocks.get(shape.header).ok_or("shape")?;
    match block.terminator.as_ref() {
        Some(crate::ir::MirTerminator::Branch { condition, .. }) => Ok(*condition),
        _ => Err("shape"),
    }
}

fn validate_header(
    function: &MirFunction,
    shape: &LoopShape,
    facts: &ValueFacts,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    addrinfo: &AddrInfo,
    condition: crate::ids::MirVReg,
    defs: &HeaderDefs<'_>,
) -> Result<HeaderScan, &'static str> {
    let block = function.blocks.get(shape.header).ok_or("shape")?;
    let mut cloned = HashSet::new();
    let mut scan = HeaderScan {
        header_read: HashSet::new(),
        header_written: HashSet::new(),
        external_pointer_read: false,
    };
    for (position, instr) in block.instrs.iter().enumerate() {
        if position == shape.compare_pos {
            validate_bound(shape, defs.header, &cloned, defs.body)?;
            continue;
        }
        let builtin = if let MirInstr::Call { .. } = instr {
            Some(allowed_call(function, instr, builtins)?)
        } else {
            allowed_setup(instr, facts, addrinfo)?;
            None
        };
        validate_operands(instr, shape, defs.header, defs.body, &cloned)?;
        if let Some(dest) = instr_dest(instr) {
            if dest == shape.index || dest == condition {
                return Err("header_unsupported");
            }
            cloned.insert(dest);
        }
        collect_slots(instr, builtin, addrinfo, &mut scan);
    }
    Ok(scan)
}

fn validate_bound(
    shape: &LoopShape,
    header_defined: &HashSet<crate::ids::MirVReg>,
    cloned: &HashSet<crate::ids::MirVReg>,
    body_defs: &HashSet<crate::ids::MirVReg>,
) -> Result<(), &'static str> {
    if shape.bound == shape.index || body_defs.contains(&shape.bound) {
        return Err("bound_varying");
    }
    if header_defined.contains(&shape.bound) && !cloned.contains(&shape.bound) {
        return Err("header_unsupported");
    }
    Ok(())
}

fn validate_operands(
    instr: &MirInstr,
    shape: &LoopShape,
    header_defined: &HashSet<crate::ids::MirVReg>,
    body_defs: &HashSet<crate::ids::MirVReg>,
    cloned: &HashSet<crate::ids::MirVReg>,
) -> Result<(), &'static str> {
    for operand in read_operands(instr) {
        if operand == shape.index || body_defs.contains(&operand) {
            return Err("bound_varying");
        }
        if header_defined.contains(&operand) && !cloned.contains(&operand) {
            return Err("header_unsupported");
        }
    }
    Ok(())
}

fn allowed_call(
    function: &MirFunction,
    instr: &MirInstr,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> Result<BuiltinFunction, &'static str> {
    let MirInstr::Call {
        callee, args, sret, ..
    } = instr
    else {
        return Err("Call");
    };
    if sret.is_some() || args.len() > 4 {
        return Err("Call");
    }
    let resolved = resolve_functions(function);
    let Some(id) = resolved.get(callee).copied() else {
        return Err("Call");
    };
    let Some(builtin) = builtins.get(&id).copied() else {
        return Err("Call");
    };
    match builtin {
        BuiltinFunction::Len
        | BuiltinFunction::Strlen
        | BuiltinFunction::AbsI64
        | BuiltinFunction::CtzI64
        | BuiltinFunction::MinI64
        | BuiltinFunction::MaxI64 => Ok(builtin),
        _ => Err("Call"),
    }
}

fn allowed_setup(
    instr: &MirInstr,
    facts: &ValueFacts,
    addrinfo: &AddrInfo,
) -> Result<(), &'static str> {
    match instr {
        MirInstr::Load { address, .. } | MirInstr::LoadBe { address, .. } => {
            if addrinfo.slot(*address).is_some() {
                Ok(())
            } else {
                Err("header_unsupported")
            }
        }
        MirInstr::MemCopy { dest, source, .. } => {
            if addrinfo.slot(*dest).is_some() && addrinfo.slot(*source).is_some() {
                Ok(())
            } else {
                Err("header_unsupported")
            }
        }
        MirInstr::Unary {
            op: UnaryOp::Dereference,
            ..
        } => Err("header_unsupported"),
        MirInstr::Binary {
            op: BinaryOp::Divide | BinaryOp::Remainder,
            right,
            ..
        } => {
            let safe = facts
                .constant(*right)
                .is_some_and(|value| value != 0 && value != u64::MAX);
            if safe {
                Ok(())
            } else {
                Err("header_unsupported")
            }
        }
        _ if movable_setup(instr, facts) => Ok(()),
        _ => Err("header_unsupported"),
    }
}

fn collect_slots(
    instr: &MirInstr,
    builtin: Option<BuiltinFunction>,
    addrinfo: &AddrInfo,
    scan: &mut HeaderScan,
) {
    match instr {
        MirInstr::Load { address, .. } | MirInstr::LoadBe { address, .. } => {
            if let Some(slot) = addrinfo.slot(*address) {
                scan.header_read.insert(slot);
            }
        }
        MirInstr::MemCopy { dest, source, .. } => {
            if let Some(slot) = addrinfo.slot(*source) {
                scan.header_read.insert(slot);
            }
            if let Some(slot) = addrinfo.slot(*dest) {
                scan.header_written.insert(slot);
            }
        }
        MirInstr::Call { args, .. } => {
            if let Some(builtin) = builtin {
                collect_call_slots(builtin, args, addrinfo, scan);
            }
        }
        MirInstr::Store { address, .. }
        | MirInstr::StoreBe { address, .. }
        | MirInstr::Zero { address, .. } => {
            if let Some(slot) = addrinfo.slot(*address) {
                scan.header_written.insert(slot);
            }
        }
        _ => {}
    }
}

fn collect_call_slots(
    builtin: BuiltinFunction,
    args: &[crate::ids::MirVReg],
    addrinfo: &AddrInfo,
    scan: &mut HeaderScan,
) {
    let argument = args.first().copied();
    let slot = argument.and_then(|arg| addrinfo.slot(arg));
    match builtin {
        BuiltinFunction::Len => match slot {
            Some(slot) => {
                scan.header_read.insert(slot);
            }
            None => scan.external_pointer_read = true,
        },
        BuiltinFunction::Strlen => {
            scan.external_pointer_read = true;
            if let Some(slot) = slot {
                scan.header_read.insert(slot);
            }
        }
        _ => {}
    }
}

fn validate_effects(scan: &HeaderScan, effects: &MemoryEffects) -> Result<(), &'static str> {
    let conflict = effects
        .slot_writes
        .iter()
        .any(|slot| scan.header_read.contains(slot) || scan.header_written.contains(slot));
    if conflict {
        return Err("bound_varying");
    }
    if effects.pointer_write && scan.external_pointer_read {
        return Err("bound_varying");
    }
    Ok(())
}

fn allocate_plan(
    function: &mut MirFunction,
    shape: &LoopShape,
    header_instrs: &[MirInstr],
    header_defined: HashSet<crate::ids::MirVReg>,
) -> Result<HeaderPlan, &'static str> {
    let mut map = HashMap::new();
    for (position, instr) in header_instrs.iter().enumerate() {
        if position == shape.compare_pos {
            continue;
        }
        if let Some(dest) = instr_dest(instr) {
            let ty = function
                .vregs
                .get(dest.index())
                .map_or(Ty::Any, |info| info.ty.clone());
            let fresh = fresh_vreg(function, ty);
            map.insert(dest, fresh);
        }
    }
    let mapped_bound = if header_defined.contains(&shape.bound) {
        *map.get(&shape.bound).ok_or("header_unsupported")?
    } else {
        shape.bound
    };
    Ok(HeaderPlan {
        map,
        defined: header_defined,
        mapped_bound,
    })
}
