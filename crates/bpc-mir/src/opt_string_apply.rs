use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator};
use crate::opt::defined_vreg;
use crate::opt_inline::resolve_functions;
use crate::opt_string_cfg::new_vreg;
use crate::opt_string_fresh::call_is_fresh;
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_typecheck::{IntKind, Ty};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
pub enum Action {
    Direct(MirVReg),
    Guarded(MirVReg, MirVReg),
}

pub fn mem_free_type() -> Ty {
    Ty::Fn {
        params: vec![Ty::Int(IntKind::I64)],
        ret: Box::new(Ty::Int(IntKind::I64)),
    }
}

pub fn insert_own_defs(
    function: &mut MirFunction,
    owned: &[bool],
    own_map: &[Option<MirVReg>],
    fresh: &HashSet<FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) {
    let mut init = Vec::new();
    for vreg in own_map.iter().flatten() {
        init.push(MirInstr::Const {
            dest: *vreg,
            value: MirConst::Int(0),
        });
    }
    if let Some(entry) = function.blocks.get_mut(function.entry.index()) {
        init.append(&mut entry.instrs);
        entry.instrs = init;
    }
    let callees = resolve_functions(function);
    for block in &mut function.blocks {
        let old = std::mem::take(&mut block.instrs);
        let mut instrs = Vec::with_capacity(old.len() * 2);
        for instr in old {
            let own = defined_vreg(&instr).and_then(|dest| {
                let own_vreg = own_map.get(dest.index()).copied().flatten()?;
                Some(own_def_instr(
                    own_vreg, &instr, owned, own_map, &callees, builtins, fresh,
                ))
            });
            instrs.push(instr);
            if let Some(def) = own {
                instrs.push(def);
            }
        }
        block.instrs = instrs;
    }
}

fn own_def_instr(
    dest: MirVReg,
    instr: &MirInstr,
    owned: &[bool],
    own_map: &[Option<MirVReg>],
    callees: &HashMap<MirVReg, FunctionId>,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    fresh: &HashSet<FunctionId>,
) -> MirInstr {
    if let MirInstr::Call { callee, .. } = instr
        && call_is_fresh(*callee, callees, builtins, fresh)
    {
        return MirInstr::Const {
            dest,
            value: MirConst::Int(1),
        };
    }
    if let MirInstr::Copy { source, .. } = instr {
        if owned.get(source.index()).copied().unwrap_or(false) {
            return MirInstr::Const {
                dest,
                value: MirConst::Int(1),
            };
        }
        if let Some(Some(source_own)) = own_map.get(source.index()) {
            return MirInstr::Copy {
                dest,
                source: *source_own,
            };
        }
    }
    MirInstr::Const {
        dest,
        value: MirConst::Int(0),
    }
}

pub fn apply_actions(
    function: &mut MirFunction,
    instr_actions: &HashMap<(usize, usize), Vec<Action>>,
    edge_actions: &HashMap<(usize, MirBlockId), Vec<Action>>,
    mem_free_id: FunctionId,
) {
    if instr_actions.is_empty() && edge_actions.is_empty() {
        return;
    }
    let free_fn = new_vreg(function, mem_free_type());
    let mut block_indices: Vec<usize> = instr_actions.keys().map(|(block, _)| *block).collect();
    block_indices.sort_unstable();
    block_indices.dedup();
    for b in block_indices {
        let old = match function.blocks.get_mut(b) {
            Some(block) => std::mem::take(&mut block.instrs),
            None => continue,
        };
        let mut instrs = Vec::with_capacity(old.len() * 2);
        for (p, instr) in old.into_iter().enumerate() {
            instrs.push(instr);
            if let Some(actions) = instr_actions.get(&(b, p)) {
                for action in actions {
                    emit_action(function, &mut instrs, *action, free_fn);
                }
            }
        }
        if let Some(block) = function.blocks.get_mut(b) {
            block.instrs = instrs;
        }
    }
    let entry = function.entry.index();
    if let Some(block) = function.blocks.get_mut(entry) {
        block.instrs.insert(
            0,
            MirInstr::FuncAddr {
                dest: free_fn,
                function: mem_free_id,
            },
        );
    }
    let mut keys: Vec<(usize, MirBlockId)> = edge_actions.keys().copied().collect();
    keys.sort();
    for (b, target) in keys {
        let Some(actions) = edge_actions.get(&(b, target)) else {
            continue;
        };
        let new_id = MirBlockId::new(function.blocks.len());
        let mut instrs = Vec::new();
        for action in actions {
            emit_action(function, &mut instrs, *action, free_fn);
        }
        function.blocks.push(MirBlock {
            instrs,
            terminator: Some(MirTerminator::Goto(target)),
        });
        redirect_edge(function, b, target, new_id);
    }
}

fn emit_action(
    function: &mut MirFunction,
    instrs: &mut Vec<MirInstr>,
    action: Action,
    free_fn: MirVReg,
) {
    match action {
        Action::Direct(target) => {
            instrs.push(MirInstr::Call {
                dest: None,
                callee: free_fn,
                args: vec![target],
                sret: None,
            });
        }
        Action::Guarded(target, own) => {
            let null = new_vreg(function, Ty::String);
            instrs.push(MirInstr::Const {
                dest: null,
                value: MirConst::Null,
            });
            let selected = new_vreg(function, Ty::String);
            instrs.push(MirInstr::Select {
                dest: selected,
                condition: own,
                then_value: target,
                else_value: null,
            });
            instrs.push(MirInstr::Call {
                dest: None,
                callee: free_fn,
                args: vec![selected],
                sret: None,
            });
        }
    }
}

fn redirect_edge(function: &mut MirFunction, from: usize, target: MirBlockId, replace: MirBlockId) {
    let Some(block) = function.blocks.get_mut(from) else {
        return;
    };
    let Some(term) = block.terminator.as_mut() else {
        return;
    };
    match term {
        MirTerminator::Goto(to) => {
            if *to == target {
                *to = replace;
            }
        }
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            if *then_block == target {
                *then_block = replace;
            }
            if *else_block == target {
                *else_block = replace;
            }
        }
        _ => {}
    }
}
