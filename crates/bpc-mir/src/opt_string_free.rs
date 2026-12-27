use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirFunction, MirProgram};
use crate::opt::defined_vreg;
use crate::opt_string_apply::{Action, apply_actions, insert_own_defs};
use crate::opt_string_cfg::{alias_roots, class_members, new_vreg, vtype};
use crate::opt_string_escape::{escape_roots, escape_summaries};
use crate::opt_string_fresh::{fresh_functions, maybe_owned_vregs, owned_vregs};
use crate::opt_string_live::{
    Liveness, analyze, derived_set, edge_targets, group_live, live_before_instr, param_set,
};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

struct Ctx<'a> {
    function: &'a MirFunction,
    owned: &'a [bool],
    maybe: &'a [bool],
    own_map: &'a [Option<MirVReg>],
    derived: &'a [bool],
}

impl Ctx<'_> {
    fn base_target(&self, index: usize) -> bool {
        if self.derived.get(index).copied().unwrap_or(true) {
            return false;
        }
        matches!(
            vtype(self.function, MirVReg::new(index)),
            Ty::String | Ty::Ptr(_) | Ty::Ref(_) | Ty::MutRef(_)
        )
    }
}

const MAX_FREE_INSTRS: usize = 4_096;
const MAX_FREE_VREGS: usize = 8_192;

pub fn free_strings(program: &mut MirProgram) {
    let mem_free_id = mem_free_id(program);
    let builtins: HashMap<FunctionId, BuiltinFunction> = program.builtins.iter().copied().collect();
    let fresh = fresh_functions(program, &builtins);
    let summaries = escape_summaries(program, &builtins);
    let count = program.functions.len();
    for index in 0..count {
        let Some(function) = program.functions.get_mut(index) else {
            continue;
        };
        if function.secret || function.blocks.is_empty() {
            continue;
        }
        free_function(function, &builtins, &fresh, &summaries, mem_free_id);
    }
}

fn mem_free_id(program: &mut MirProgram) -> FunctionId {
    if let Some((id, _)) = program
        .builtins
        .iter()
        .find(|(_, kind)| *kind == BuiltinFunction::MemFree)
    {
        return *id;
    }
    let mut next = 0_usize;
    for function in &program.functions {
        next = next.max(function.id.index().saturating_add(1));
    }
    for (id, _) in &program.builtins {
        next = next.max(id.index().saturating_add(1));
    }
    let id = FunctionId::new(next);
    program.builtins.push((id, BuiltinFunction::MemFree));
    id
}

fn free_function(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    fresh: &HashSet<FunctionId>,
    summaries: &HashMap<FunctionId, Vec<bool>>,
    mem_free_id: FunctionId,
) {
    let orig_vars = function.vregs.len();
    if orig_vars == 0
        || orig_vars > MAX_FREE_VREGS
        || function
            .blocks
            .iter()
            .map(|block| block.instrs.len())
            .sum::<usize>()
            > MAX_FREE_INSTRS
        || !function
            .vregs
            .iter()
            .any(|info| matches!(info.ty, Ty::String))
    {
        return;
    }
    let roots = alias_roots(function);
    let members = class_members(&roots);
    let owned = owned_vregs(function, builtins, fresh);
    let maybe = maybe_owned_vregs(function, builtins, fresh);
    let escaped = escape_roots(function, &roots, builtins, summaries);
    let params = param_set(function);
    let derived = derived_set(function);
    let mut own_map: Vec<Option<MirVReg>> = vec![None; orig_vars];
    for index in 0..orig_vars {
        if maybe.get(index).copied().unwrap_or(false) && !owned.get(index).copied().unwrap_or(false)
        {
            let vreg = new_vreg(function, Ty::Bool);
            if let Some(slot) = own_map.get_mut(index) {
                *slot = Some(vreg);
            }
        }
    }
    if own_map.iter().any(Option::is_some) {
        insert_own_defs(function, &owned, &own_map, fresh, builtins);
    }
    let live = analyze(function);
    let ctx = Ctx {
        function,
        owned: &owned,
        maybe: &maybe,
        own_map: &own_map,
        derived: &derived,
    };
    let mut instr_actions: HashMap<(usize, usize), Vec<Action>> = HashMap::new();
    let mut edge_actions: HashMap<(usize, MirBlockId), Vec<Action>> = HashMap::new();
    for root in 0..orig_vars.min(members.len()) {
        let Some(group) = members.get(root) else {
            continue;
        };
        if group.is_empty() || !candidate_group(&ctx, group, root, &escaped, &params) {
            continue;
        }
        plan_group(&ctx, group, &live, &mut instr_actions, &mut edge_actions);
    }
    apply_actions(function, &instr_actions, &edge_actions, mem_free_id);
}

fn candidate_group(
    ctx: &Ctx<'_>,
    group: &[usize],
    root: usize,
    escaped: &[bool],
    params: &[bool],
) -> bool {
    if escaped.get(root).copied().unwrap_or(true) {
        return false;
    }
    let mut any_maybe = false;
    let mut any_target = false;
    for &member in group {
        if params.get(member).copied().unwrap_or(false) {
            return false;
        }
        if ctx.maybe.get(member).copied().unwrap_or(false) {
            any_maybe = true;
        }
        if ctx.base_target(member) {
            any_target = true;
        }
    }
    any_maybe && any_target
}

fn plan_group(
    ctx: &Ctx<'_>,
    group: &[usize],
    live: &Liveness,
    instr_actions: &mut HashMap<(usize, usize), Vec<Action>>,
    edge_actions: &mut HashMap<(usize, MirBlockId), Vec<Action>>,
) {
    let member_set: HashSet<usize> = group.iter().copied().collect();
    let blocks = ctx.function.blocks.len();
    for b in 0..blocks {
        let count = ctx.function.blocks[b].instrs.len();
        for p in 0..count {
            let after = &live.after[b][p];
            if group_live(group, after) {
                continue;
            }
            let instr = &ctx.function.blocks[b].instrs[p];
            let fresh_def = defined_vreg(instr).filter(|reg| {
                member_set.contains(&reg.index())
                    && ctx.maybe.get(reg.index()).copied().unwrap_or(false)
            });
            let live_before = crate::opt_string_cfg::instr_uses(instr)
                .into_iter()
                .any(|reg| member_set.contains(&reg.index()));
            if !live_before && fresh_def.is_none() {
                continue;
            }
            let before = live_before_instr(instr, after);
            if let Some(action) = choose_action(ctx, group, &before, fresh_def) {
                instr_actions.entry((b, p)).or_default().push(action);
            }
        }
    }
    for b in 0..blocks {
        if !group_live(group, &live.live_out[b]) {
            continue;
        }
        let Some(term) = ctx.function.blocks[b].terminator.as_ref() else {
            continue;
        };
        for target in edge_targets(term) {
            let Some(live_in) = live.live_in.get(target.index()) else {
                continue;
            };
            if group_live(group, live_in) {
                continue;
            }
            if let Some(action) = choose_action(ctx, group, &live.live_out[b], None) {
                edge_actions.entry((b, target)).or_default().push(action);
            }
        }
    }
}

fn choose_action(
    ctx: &Ctx<'_>,
    group: &[usize],
    live_set: &[bool],
    fresh_def: Option<MirVReg>,
) -> Option<Action> {
    if let Some(reg) = fresh_def {
        let index = reg.index();
        if ctx.base_target(index) && ctx.owned.get(index).copied().unwrap_or(false) {
            return Some(Action::Direct(reg));
        }
    }
    let mut best_owned: Option<usize> = None;
    let mut best_mixed: Option<usize> = None;
    for &member in group {
        if !live_set.get(member).copied().unwrap_or(false) || !ctx.base_target(member) {
            continue;
        }
        if ctx.owned.get(member).copied().unwrap_or(false) {
            best_owned = Some(best_owned.map_or(member, |cur| cur.min(member)));
        } else if ctx.maybe.get(member).copied().unwrap_or(false)
            && ctx.own_map.get(member).copied().flatten().is_some()
        {
            best_mixed = Some(best_mixed.map_or(member, |cur| cur.min(member)));
        }
    }
    if let Some(member) = best_owned {
        return Some(Action::Direct(MirVReg::new(member)));
    }
    if let Some(member) = best_mixed
        && let Some(Some(own)) = ctx.own_map.get(member).copied()
    {
        return Some(Action::Guarded(MirVReg::new(member), own));
    }
    if let Some(reg) = fresh_def {
        let index = reg.index();
        if ctx.base_target(index)
            && ctx.maybe.get(index).copied().unwrap_or(false)
            && let Some(Some(own)) = ctx.own_map.get(index).copied()
        {
            return Some(Action::Guarded(reg, own));
        }
    }
    None
}
