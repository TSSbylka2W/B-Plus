use crate::ids::MirVReg;
use crate::ir::{MirFunction, MirInstr, MirProgram};
use crate::opt_inline::resolve_functions;
use crate::opt_whole_apply::rewrite_caller;
use crate::opt_whole_clone::{build_variant, variant_name};
use crate::opt_whole_consts::constants;
use crate::opt_whole_sites::{entry_function, escaped_functions, param_redefined};
use bpc_hir::FunctionId;
use bpc_typecheck::Ty;
use std::collections::{HashMap, HashSet};

const MAX_VARIANTS: usize = 32;
const MAX_FUNCTIONS: usize = 512;
const SPEC_MARKER: &str = "__spec_";

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Signature {
    callee: FunctionId,
    consts: Vec<Option<u64>>,
}

#[derive(Clone, Copy)]
struct Site {
    caller: usize,
    block: usize,
    position: usize,
}

pub struct Plan {
    sites: Vec<(Site, Signature)>,
    signatures: Vec<(Signature, MirFunction)>,
    existing: HashMap<Signature, FunctionId>,
}

struct State<'a> {
    functions: &'a [MirFunction],
    builtins: &'a HashSet<FunctionId>,
    escaped: &'a HashSet<FunctionId>,
    by_id: HashMap<FunctionId, usize>,
    reserved: HashSet<(FunctionId, MirVReg)>,
}

pub fn specialize_constants(program: &mut MirProgram) -> usize {
    let builtins: HashSet<FunctionId> = program.builtins.iter().map(|(id, _)| *id).collect();
    let snapshot = program.functions.clone();
    let escaped = escaped_functions(&snapshot, &builtins);
    let by_id = snapshot
        .iter()
        .enumerate()
        .map(|(index, function)| (function.id, index))
        .collect();
    let state = State {
        functions: &snapshot,
        builtins: &builtins,
        escaped: &escaped,
        by_id,
        reserved: redefined_params(&snapshot),
    };
    let plan = plan_program(&state);
    if plan.sites.is_empty() {
        return 0;
    }
    let mut ids = signature_ids(&plan, &snapshot, &program.builtins);
    apply_variants(program, &plan, &mut ids);
    apply_sites(program, &plan, &ids)
}

fn redefined_params(functions: &[MirFunction]) -> HashSet<(FunctionId, MirVReg)> {
    let mut set = HashSet::new();
    for function in functions {
        for &param in &function.params {
            if param_redefined(function, param) {
                set.insert((function.id, param));
            }
        }
    }
    set
}

fn plan_program(state: &State<'_>) -> Plan {
    let mut sites = Vec::new();
    let mut order: Vec<Signature> = Vec::new();
    let mut seen: HashSet<Signature> = HashSet::new();
    let mut existing = HashMap::new();
    for (index, caller) in state.functions.iter().enumerate() {
        if caller.secret || caller.name == "__bpc_main" {
            continue;
        }
        let found = scan_caller(state, index, caller);
        for (site, signature) in found {
            let known_name = state
                .by_id
                .get(&signature.callee)
                .and_then(|slot| state.functions.get(*slot))
                .map(|target| variant_name(target, &signature.consts));
            if let Some(name) = known_name
                && let Some(known) = state
                    .functions
                    .iter()
                    .find(|function| function.name == name)
            {
                existing.insert(signature.clone(), known.id);
            } else if !seen.contains(&signature) {
                if order.len() >= MAX_VARIANTS {
                    continue;
                }
                seen.insert(signature.clone());
                order.push(signature.clone());
            }
            sites.push((site, signature));
        }
    }
    let mut signatures = Vec::with_capacity(order.len());
    for signature in order {
        let Some(&callee_index) = state.by_id.get(&signature.callee) else {
            continue;
        };
        let Some(callee) = state.functions.get(callee_index) else {
            continue;
        };
        let name = variant_name(callee, &signature.consts);
        signatures.push((signature, with_name(callee, name)));
    }
    Plan {
        sites,
        signatures,
        existing,
    }
}

fn with_name(callee: &MirFunction, name: String) -> MirFunction {
    let mut copy = callee.clone();
    copy.name = name;
    copy
}

fn scan_caller(
    state: &State<'_>,
    caller_index: usize,
    caller: &MirFunction,
) -> Vec<(Site, Signature)> {
    let values = constants(caller);
    let resolved = resolve_functions(caller);
    let mut sites = Vec::new();
    for (block, body) in caller.blocks.iter().enumerate() {
        for (position, instr) in body.instrs.iter().enumerate() {
            let MirInstr::Call { callee, args, .. } = instr else {
                continue;
            };
            let Some(target_id) = resolved.get(callee).copied() else {
                continue;
            };
            let signature = match_signature(state, target_id, args, &values);
            if let Some(signature) = signature {
                sites.push((
                    Site {
                        caller: caller_index,
                        block,
                        position,
                    },
                    signature,
                ));
            }
        }
    }
    sites
}

fn match_signature(
    state: &State<'_>,
    target_id: FunctionId,
    args: &[MirVReg],
    values: &HashMap<MirVReg, u64>,
) -> Option<Signature> {
    if state.builtins.contains(&target_id) || state.escaped.contains(&target_id) {
        return None;
    }
    let target = state
        .by_id
        .get(&target_id)
        .and_then(|index| state.functions.get(*index))?;
    if target.secret
        || entry_function(target)
        || target.name.contains(SPEC_MARKER)
        || target.params.len() != args.len()
    {
        return None;
    }
    let mut consts = Vec::with_capacity(args.len());
    let mut any = false;
    for (&param, &arg) in target.params.iter().zip(args) {
        let ty = target.vregs.get(param.index())?.ty.clone();
        let eligible =
            matches!(ty, Ty::Int(_) | Ty::Bool) && !state.reserved.contains(&(target_id, param));
        let value = if eligible {
            values.get(&arg).copied()
        } else {
            None
        };
        any |= value.is_some();
        consts.push(value);
    }
    any.then_some(Signature {
        callee: target_id,
        consts,
    })
}

fn signature_ids(
    plan: &Plan,
    functions: &[MirFunction],
    builtins: &[(FunctionId, bpc_hir::BuiltinFunction)],
) -> HashMap<Signature, FunctionId> {
    let mut ids = plan.existing.clone();
    let mut next = 0_usize;
    for function in functions {
        next = next.max(function.id.index().saturating_add(1));
    }
    for (id, _) in builtins {
        next = next.max(id.index().saturating_add(1));
    }
    for (signature, _) in &plan.signatures {
        if ids.contains_key(signature) {
            continue;
        }
        ids.insert(signature.clone(), FunctionId::new(next));
        next = next.saturating_add(1);
    }
    ids
}

fn apply_variants(program: &mut MirProgram, plan: &Plan, ids: &mut HashMap<Signature, FunctionId>) {
    let existing: HashSet<FunctionId> = program.functions.iter().map(|f| f.id).collect();
    for (signature, prototype) in &plan.signatures {
        let Some(id) = ids.get(signature).copied() else {
            continue;
        };
        if existing.contains(&id) {
            continue;
        }
        if program.functions.len() >= MAX_FUNCTIONS {
            ids.remove(signature);
            continue;
        }
        if let Some(variant) =
            build_variant(prototype, id, prototype.name.clone(), &signature.consts)
        {
            program.functions.push(variant);
        } else {
            ids.remove(signature);
        }
    }
}

fn apply_sites(
    program: &mut MirProgram,
    plan: &Plan,
    ids: &HashMap<Signature, FunctionId>,
) -> usize {
    let mut by_caller: HashMap<usize, Vec<(usize, usize, FunctionId)>> = HashMap::new();
    for (site, signature) in &plan.sites {
        let Some(&id) = ids.get(signature) else {
            continue;
        };
        by_caller
            .entry(site.caller)
            .or_default()
            .push((site.block, site.position, id));
    }
    let mut count = 0;
    for (caller_index, entries) in by_caller {
        let Some(caller) = program.functions.get_mut(caller_index) else {
            continue;
        };
        count += rewrite_caller(caller, &entries);
    }
    count
}
