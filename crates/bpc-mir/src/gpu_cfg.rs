use crate::ir::{MirFunction, MirTerminator};

pub fn successors(function: &MirFunction, block: usize) -> Vec<usize> {
    let Some(item) = function.blocks.get(block) else {
        return Vec::new();
    };
    let Some(terminator) = item.terminator.as_ref() else {
        return Vec::new();
    };
    match terminator {
        MirTerminator::Goto(target) => one_target(function, *target),
        MirTerminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            let first = then_block.index();
            let second = else_block.index();
            if first == second {
                one_target(function, *then_block)
            } else {
                one_or_two(function, first, second)
            }
        }
        MirTerminator::Return(_) | MirTerminator::Unreachable => Vec::new(),
    }
}

fn one_target(function: &MirFunction, target: crate::ids::MirBlockId) -> Vec<usize> {
    let index = target.index();
    if index < function.blocks.len() {
        vec![index]
    } else {
        Vec::new()
    }
}

fn one_or_two(function: &MirFunction, first: usize, second: usize) -> Vec<usize> {
    let count = function.blocks.len();
    let mut result = Vec::new();
    if first < count {
        result.push(first);
    }
    if second < count && second != first {
        result.push(second);
    }
    result
}

pub fn reachable(function: &MirFunction) -> Vec<bool> {
    let count = function.blocks.len();
    let mut seen = vec![false; count];
    let entry = function.entry.index();
    if entry >= count {
        return seen;
    }
    let mut stack = vec![entry];
    seen[entry] = true;
    while let Some(block) = stack.pop() {
        for next in successors(function, block) {
            if !seen[next] {
                seen[next] = true;
                stack.push(next);
            }
        }
    }
    seen
}

pub fn can_exit(function: &MirFunction) -> Vec<bool> {
    let count = function.blocks.len();
    let mut exits = vec![false; count];
    for (block, exit) in exits.iter_mut().enumerate() {
        if successors(function, block).is_empty() {
            *exit = true;
        }
    }
    loop {
        let mut changed = false;
        for block in 0..count {
            if exits[block] {
                continue;
            }
            if successors(function, block)
                .iter()
                .any(|next| exits[*next])
            {
                exits[block] = true;
                changed = true;
            }
        }
        if !changed {
            return exits;
        }
    }
}

pub fn postdominators(function: &MirFunction) -> Vec<Vec<bool>> {
    let count = function.blocks.len();
    let mut post = vec![vec![true; count]; count];
    for block in 0..count {
        let next = successors(function, block);
        if next.is_empty() {
            let mut set = vec![false; count];
            set[block] = true;
            post[block] = set;
        }
    }
    loop {
        let mut changed = false;
        for block in 0..count {
            let next = successors(function, block);
            if next.is_empty() {
                continue;
            }
            let mut set = vec![true; count];
            for target in next {
                for index in 0..count {
                    set[index] &= post[target][index];
                }
            }
            set[block] = true;
            if set != post[block] {
                post[block] = set;
                changed = true;
            }
        }
        if !changed {
            return post;
        }
    }
}

pub fn immediate_postdominator(
    block: usize,
    post: &[Vec<bool>],
    exits: &[bool],
) -> Option<usize> {
    if !exits.get(block).copied().unwrap_or(false) {
        return None;
    }
    let mut best: Option<(usize, usize)> = None;
    for (candidate, dominated) in post.get(block)?.iter().enumerate() {
        if candidate == block || !*dominated || !exits[candidate] {
            continue;
        }
        let weight = post[candidate].iter().filter(|value| **value).count();
        if best.is_none_or(|(_, current)| weight > current) {
            best = Some((candidate, weight));
        }
    }
    best.map(|(candidate, _)| candidate)
}

pub fn control_dependent(
    function: &MirFunction,
    branch: usize,
    join: Option<usize>,
) -> Vec<bool> {
    let count = function.blocks.len();
    let mut marked = vec![false; count];
    let mut stack = successors(function, branch);
    while let Some(block) = stack.pop() {
        if Some(block) == join || marked[block] {
            continue;
        }
        marked[block] = true;
        for next in successors(function, block) {
            if Some(next) != join {
                stack.push(next);
            }
        }
    }
    marked
}
