use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr};
use crate::opt::defined_vreg;
use crate::opt_inline::resolve_functions;
use crate::opt_string_cfg::instr_uses;
use bpc_hir::{BuiltinFunction, FunctionId};
use std::collections::HashMap;

#[derive(Clone)]
struct Alloc {
    block: usize,
    pos: usize,
    dest: MirVReg,
    size: u64,
    zeroed: bool,
}

fn defs_and_consts(function: &MirFunction) -> (Vec<u32>, HashMap<MirVReg, u64>) {
    let mut defs = vec![0_u32; function.vregs.len()];
    let mut bump = |reg: MirVReg| {
        if let Some(count) = defs.get_mut(reg.index()) {
            *count = count.saturating_add(1);
        }
    };
    for param in &function.params {
        bump(*param);
    }
    for block in &function.blocks {
        for instr in &block.instrs {
            if let Some(dest) = defined_vreg(instr) {
                bump(dest);
            }
        }
    }
    let mut consts = HashMap::new();
    for block in &function.blocks {
        for instr in &block.instrs {
            if let MirInstr::Const {
                dest,
                value: MirConst::Int(bits),
            } = instr
                && defs.get(dest.index()).copied() == Some(1)
            {
                consts.insert(*dest, *bits);
            }
        }
    }
    for _ in 0..8 {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                let MirInstr::Copy { dest, source } = instr else {
                    continue;
                };
                if defs.get(dest.index()).copied() == Some(1)
                    && !consts.contains_key(dest)
                    && let Some(&bits) = consts.get(source)
                {
                    consts.insert(*dest, bits);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    (defs, consts)
}

fn collect_allocs(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    resolved: &HashMap<MirVReg, FunctionId>,
    consts: &HashMap<MirVReg, u64>,
) -> Vec<Alloc> {
    let mut allocs = Vec::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (pos, instr) in block.instrs.iter().enumerate() {
            let MirInstr::Call {
                dest: Some(dest),
                callee,
                args,
                ..
            } = instr
            else {
                continue;
            };
            let Some(kind) = resolved
                .get(callee)
                .and_then(|id| builtins.get(id).copied())
            else {
                continue;
            };
            let zeroed = match kind {
                BuiltinFunction::MemAlloc => false,
                BuiltinFunction::MemAllocZeroed => true,
                _ => continue,
            };
            let Some(size) = args.first().and_then(|arg| consts.get(arg)).copied() else {
                continue;
            };
            if args.len() == 1 && size > 0 {
                allocs.push(Alloc {
                    block: block_index,
                    pos,
                    dest: *dest,
                    size,
                    zeroed,
                });
            }
        }
    }
    allocs
}

fn alias_roots(function: &MirFunction, allocs: &[Alloc], defs: &[u32]) -> HashMap<MirVReg, usize> {
    let mut roots: HashMap<MirVReg, usize> = allocs
        .iter()
        .enumerate()
        .map(|(index, alloc)| (alloc.dest, index))
        .collect();
    for _ in 0..8 {
        let mut changed = false;
        for block in &function.blocks {
            for instr in &block.instrs {
                let (MirInstr::Copy { dest, source }
                | MirInstr::Cast {
                    dest,
                    operand: source,
                    ..
                }) = instr
                else {
                    continue;
                };
                if defs.get(dest.index()).copied() == Some(1)
                    && !roots.contains_key(dest)
                    && let Some(&root) = roots.get(source)
                {
                    roots.insert(*dest, root);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    roots
}

fn free_targets(
    function: &MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
    resolved: &HashMap<MirVReg, FunctionId>,
    roots: &HashMap<MirVReg, usize>,
) -> Vec<(usize, usize, usize)> {
    let mut frees = Vec::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (pos, instr) in block.instrs.iter().enumerate() {
            let MirInstr::Call { callee, args, .. } = instr else {
                continue;
            };
            let is_free = resolved
                .get(callee)
                .and_then(|id| builtins.get(id).copied())
                == Some(BuiltinFunction::MemFree);
            if is_free
                && args.len() == 1
                && let Some(&root) = roots.get(&args[0])
            {
                frees.push((block_index, pos, root));
            }
        }
    }
    frees
}

fn last_uses(
    function: &MirFunction,
    roots: &HashMap<MirVReg, usize>,
) -> Vec<Option<(usize, usize)>> {
    let mut last: Vec<Option<(usize, usize)>> = vec![None; roots.len()];
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (pos, instr) in block.instrs.iter().enumerate() {
            for used in instr_uses(instr) {
                if let Some(&root) = roots.get(&used) {
                    last[root] = Some((block_index, pos));
                }
            }
        }
    }
    last
}

pub fn color_buffers(
    function: &mut MirFunction,
    builtins: &HashMap<FunctionId, BuiltinFunction>,
) -> bool {
    let resolved = resolve_functions(function);
    let (defs, consts) = defs_and_consts(function);
    let allocs = collect_allocs(function, builtins, &resolved, &consts);
    if allocs.len() < 2 {
        return false;
    }
    let roots = alias_roots(function, &allocs, &defs);
    let frees = free_targets(function, builtins, &resolved, &roots);
    let last = last_uses(function, &roots);
    let mut free_of: Vec<Option<(usize, usize)>> = vec![None; allocs.len()];
    let mut free_count = vec![0_u32; allocs.len()];
    for &(block, pos, root) in &frees {
        if let Some(count) = free_count.get_mut(root) {
            *count = count.saturating_add(1);
        }
        if let Some(entry) = free_of.get_mut(root) {
            *entry = Some((block, pos));
        }
    }
    let mut used = vec![false; allocs.len()];
    let mut replace: HashMap<(usize, usize), usize> = HashMap::new();
    let mut remove: Vec<(usize, usize)> = Vec::new();
    for (b_index, b) in allocs.iter().enumerate() {
        if used[b_index] {
            continue;
        }
        for (a_index, a) in allocs.iter().enumerate() {
            if a_index == b_index
                || used[a_index]
                || a.block != b.block
                || b.pos <= a.pos
                || b.size > a.size
                || free_count[a_index] != 1
            {
                continue;
            }
            let Some((free_block, free_pos)) = free_of[a_index] else {
                continue;
            };
            let Some(Some((use_block, use_pos))) = last.get(a_index) else {
                continue;
            };
            if *use_block != free_block
                || *use_pos != free_pos
                || free_pos >= b.pos
                || function.vregs.get(a.dest.index()).map(|info| &info.ty)
                    != function.vregs.get(b.dest.index()).map(|info| &info.ty)
            {
                continue;
            }
            used[a_index] = true;
            used[b_index] = true;
            remove.push((free_block, free_pos));
            replace.insert((b.block, b.pos), a_index);
            break;
        }
    }
    if replace.is_empty() {
        return false;
    }
    for block_index in 0..function.blocks.len() {
        let block = &mut function.blocks[block_index];
        let mut rebuilt = Vec::with_capacity(block.instrs.len());
        for (pos, instr) in block.instrs.drain(..).enumerate() {
            if remove.contains(&(block_index, pos)) {
                continue;
            }
            if let Some(&a_index) = replace.get(&(block_index, pos))
                && let Some(a) = allocs.get(a_index)
                && let MirInstr::Call {
                    dest: Some(dest), ..
                } = &instr
            {
                let dest = *dest;
                rebuilt.push(MirInstr::Copy {
                    dest,
                    source: a.dest,
                });
                if allocs
                    .iter()
                    .any(|b| b.block == block_index && b.pos == pos && b.zeroed)
                {
                    let size = allocs
                        .iter()
                        .find(|b| b.block == block_index && b.pos == pos)
                        .map_or(0, |b| b.size);
                    rebuilt.push(MirInstr::Zero {
                        address: dest,
                        bytes: size,
                    });
                }
                continue;
            }
            rebuilt.push(instr);
        }
        block.instrs = rebuilt;
    }
    true
}
