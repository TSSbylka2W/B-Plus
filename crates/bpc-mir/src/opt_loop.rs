use crate::ir::{MirFunction, MirTerminator};

pub struct Loop {
    pub nodes: Vec<usize>,
    pub preheader: Option<usize>,
}

pub fn find_loops(function: &MirFunction) -> Vec<Loop> {
    let count = function.blocks.len();
    if count == 0 {
        return Vec::new();
    }
    let predecessors = collect_predecessors(function);
    let dominators = compute_dominators(&predecessors, function.entry.index());
    let mut headers: Vec<usize> = Vec::new();
    let mut sources: Vec<Vec<usize>> = Vec::new();
    for (source, block) in function.blocks.iter().enumerate() {
        for header in successors(block.terminator.as_ref()) {
            let dominated = dominators
                .get(source)
                .and_then(|row| row.get(header))
                .copied()
                .unwrap_or(false);
            if !dominated || header >= count {
                continue;
            }
            let index = headers
                .iter()
                .position(|value| *value == header)
                .unwrap_or_else(|| {
                    headers.push(header);
                    sources.push(Vec::new());
                    headers.len().saturating_sub(1)
                });
            if let Some(list) = sources.get_mut(index) {
                list.push(source);
            }
        }
    }
    let mut loops = Vec::new();
    for (index, header) in headers.into_iter().enumerate() {
        let members = collect_members(
            count,
            header,
            sources.get(index).map_or(&[][..], Vec::as_slice),
            &predecessors,
        );
        let nodes: Vec<usize> = members
            .iter()
            .enumerate()
            .filter_map(|(node, member)| member.then_some(node))
            .collect();
        if nodes.len() > 1 {
            let preheader = find_preheader(function, &predecessors, &nodes, header);
            loops.push(Loop { nodes, preheader });
        }
    }
    loops
}

fn collect_predecessors(function: &MirFunction) -> Vec<Vec<usize>> {
    let count = function.blocks.len();
    let mut predecessors = vec![Vec::new(); count];
    for (index, block) in function.blocks.iter().enumerate() {
        for target in successors(block.terminator.as_ref()) {
            if target < count
                && let Some(list) = predecessors.get_mut(target)
                && !list.contains(&index)
            {
                list.push(index);
            }
        }
    }
    predecessors
}

fn successors(terminator: Option<&MirTerminator>) -> Vec<usize> {
    match terminator {
        Some(MirTerminator::Goto(target)) => vec![target.index()],
        Some(MirTerminator::Branch {
            then_block,
            else_block,
            ..
        }) => vec![then_block.index(), else_block.index()],
        _ => Vec::new(),
    }
}

fn compute_dominators(predecessors: &[Vec<usize>], entry: usize) -> Vec<Vec<bool>> {
    let count = predecessors.len();
    let mut dominators = vec![vec![true; count]; count];
    if let Some(first) = dominators.get_mut(entry) {
        first.fill(false);
        if let Some(slot) = first.get_mut(entry) {
            *slot = true;
        }
    }
    loop {
        let mut changed = false;
        for block in 0..count {
            if block == entry {
                continue;
            }
            let mut next = vec![true; count];
            let preds = predecessors.get(block).map_or(&[][..], Vec::as_slice);
            if preds.is_empty() {
                next.fill(false);
            }
            for &pred in preds {
                if let Some(row) = dominators.get(pred) {
                    for (slot, value) in next.iter_mut().zip(row) {
                        *slot = *slot && *value;
                    }
                }
            }
            if let Some(slot) = next.get_mut(block) {
                *slot = true;
            }
            if dominators.get(block) != Some(&next) {
                if let Some(slot) = dominators.get_mut(block) {
                    *slot = next;
                }
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    dominators
}

fn collect_members(
    count: usize,
    header: usize,
    sources: &[usize],
    predecessors: &[Vec<usize>],
) -> Vec<bool> {
    let mut members = vec![false; count];
    if let Some(slot) = members.get_mut(header) {
        *slot = true;
    }
    let mut stack = Vec::new();
    for source in sources {
        if source < &count && members.get(*source).copied() == Some(false) {
            if let Some(slot) = members.get_mut(*source) {
                *slot = true;
            }
            stack.push(*source);
        }
    }
    while let Some(current) = stack.pop() {
        let preds = predecessors.get(current).map_or(&[][..], Vec::as_slice);
        for predecessor in preds {
            if predecessor < &count && members.get(*predecessor).copied() == Some(false) {
                if let Some(slot) = members.get_mut(*predecessor) {
                    *slot = true;
                }
                stack.push(*predecessor);
            }
        }
    }
    members
}

fn find_preheader(
    function: &MirFunction,
    predecessors: &[Vec<usize>],
    nodes: &[usize],
    header: usize,
) -> Option<usize> {
    let outside: Vec<usize> = predecessors
        .get(header)?
        .iter()
        .copied()
        .filter(|predecessor| !nodes.contains(predecessor))
        .collect();
    let [preheader] = outside.as_slice() else {
        return None;
    };
    let is_goto = matches!(
        function
            .blocks
            .get(*preheader)
            .and_then(|block| block.terminator.as_ref()),
        Some(MirTerminator::Goto(target)) if target.index() == header
    );
    is_goto.then_some(*preheader)
}

pub fn block_weights(function: &MirFunction) -> Vec<usize> {
    let mut weights = vec![1_usize; function.blocks.len()];
    for item in find_loops(function) {
        for node in item.nodes {
            if let Some(weight) = weights.get_mut(node) {
                *weight = weight.saturating_add(2);
            }
        }
    }
    weights
}

pub fn hot_order(weights: &[usize]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..weights.len()).collect();
    order.sort_by(|left, right| {
        let left_weight = weights.get(*left).copied().unwrap_or(0);
        let right_weight = weights.get(*right).copied().unwrap_or(0);
        right_weight.cmp(&left_weight).then_with(|| left.cmp(right))
    });
    order
}

pub fn scaled_budget(weights: &[usize], base: usize, cap: usize) -> usize {
    weights
        .iter()
        .copied()
        .fold(base, usize::saturating_add)
        .min(cap)
}
