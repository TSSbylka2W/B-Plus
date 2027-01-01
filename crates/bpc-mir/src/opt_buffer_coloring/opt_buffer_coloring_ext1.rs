use super::{
    BuiltinFunction, FunctionId, HashMap, MirFunction, MirInstr, alias_roots, collect_allocs,
    defs_and_consts, free_targets, last_uses, resolve_functions,
};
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
