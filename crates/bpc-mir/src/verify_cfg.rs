use crate::ir::{MirFunction, MirProgram, MirTerminator};
use crate::opt_string_cfg::successors;
use crate::verify_system::{Axis, AxisFinding, AxisReport};
use std::collections::VecDeque;

pub fn verify_program(program: &MirProgram) -> AxisReport {
    let mut report = AxisReport::new(
        Axis::Cfg,
        program.functions.len(),
        "CFG termination and loop safety",
    );
    for function in &program.functions {
        verify_termination(function, &mut report);
    }
    report
}

fn reachable(function: &MirFunction, succs: &[Vec<usize>]) -> Vec<bool> {
    let mut seen = vec![false; function.blocks.len()];
    let mut queue = VecDeque::new();
    queue.push_back(function.entry.index());
    while let Some(index) = queue.pop_front() {
        let Some(slot) = seen.get_mut(index) else {
            continue;
        };
        if *slot {
            continue;
        }
        *slot = true;
        for &next in succs.get(index).map_or(&[][..], Vec::as_slice) {
            queue.push_back(next);
        }
    }
    seen
}

fn predecessors(block_count: usize, succs: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut preds = vec![Vec::new(); block_count];
    for (source, targets) in succs.iter().enumerate() {
        for &target in targets {
            if let Some(row) = preds.get_mut(target)
                && !row.contains(&source)
            {
                row.push(source);
            }
        }
    }
    preds
}

fn can_terminate(function: &MirFunction, preds: &[Vec<usize>]) -> Vec<bool> {
    let mut terminates = vec![false; function.blocks.len()];
    let mut queue = VecDeque::new();
    for (index, block) in function.blocks.iter().enumerate() {
        if matches!(
            block.terminator,
            Some(MirTerminator::Return(_) | MirTerminator::Unreachable)
        ) {
            terminates[index] = true;
            queue.push_back(index);
        }
    }
    while let Some(index) = queue.pop_front() {
        for &pred in preds.get(index).map_or(&[][..], Vec::as_slice) {
            if let Some(slot) = terminates.get_mut(pred)
                && !*slot
            {
                *slot = true;
                queue.push_back(pred);
            }
        }
    }
    terminates
}

fn nonterminating_blocks(function: &MirFunction) -> Vec<usize> {
    let succs = successors(function);
    let reachable = reachable(function, &succs);
    let preds = predecessors(function.blocks.len(), &succs);
    let terminates = can_terminate(function, &preds);
    reachable
        .iter()
        .zip(terminates)
        .enumerate()
        .filter_map(|(index, (is_reachable, can_end))| (*is_reachable && !can_end).then_some(index))
        .collect()
}

fn verify_termination(function: &MirFunction, report: &mut AxisReport) {
    let bad = nonterminating_blocks(function);
    if let Some(&block) = bad.first() {
        report.push(AxisFinding::new(
            "V5-INFINITE-LOOP",
            &function.name,
            Some(block),
            format!(
                "{} reachable block(s) have no path to Return or Unreachable",
                bad.len()
            ),
        ));
    }
    let loops = crate::opt_loop::find_loops(function);
    report.checked = report.checked.saturating_add(loops.len());
}

fn has_reachable_return(function: &MirFunction) -> bool {
    let succs = successors(function);
    let reachable = reachable(function, &succs);
    function.blocks.iter().enumerate().any(|(index, block)| {
        reachable.get(index).copied().unwrap_or(false)
            && matches!(block.terminator, Some(MirTerminator::Return(_)))
    })
}

pub fn verify_cfg_transition(before: &MirFunction, after: &MirFunction) -> AxisReport {
    let mut report = AxisReport::new(Axis::Cfg, 1, "CFG transition safety");
    if has_reachable_return(before) && !has_reachable_return(after) {
        report.push(AxisFinding::new(
            "V5-RETURN-LOST",
            &after.name,
            None,
            "optimization removed every reachable Return path",
        ));
    }
    let before_bad = nonterminating_blocks(before);
    let after_bad = nonterminating_blocks(after);
    if before_bad.is_empty()
        && let Some(&block) = after_bad.first()
    {
        report.push(AxisFinding::new(
            "V5-NEW-INFINITE-LOOP",
            &after.name,
            Some(block),
            format!(
                "optimization introduced {} non-terminating reachable block(s)",
                after_bad.len()
            ),
        ));
    }
    if cfg_isomorphic(before, after) {
        report.summary.push_str("; CFG topology preserved");
    } else {
        report.summary.push_str("; CFG topology reshaped");
    }
    report
}

fn same_kind(before: Option<&MirTerminator>, after: Option<&MirTerminator>) -> bool {
    matches!(
        (before, after),
        (Some(MirTerminator::Goto(_)), Some(MirTerminator::Goto(_)))
            | (
                Some(MirTerminator::Branch { .. }),
                Some(MirTerminator::Branch { .. })
            )
            | (
                Some(MirTerminator::Return(None)),
                Some(MirTerminator::Return(None))
            )
            | (
                Some(MirTerminator::Return(Some(_))),
                Some(MirTerminator::Return(Some(_)))
            )
            | (
                Some(MirTerminator::Unreachable),
                Some(MirTerminator::Unreachable)
            )
            | (None, None)
    )
}

fn next_targets(terminator: Option<&MirTerminator>) -> Vec<usize> {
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

pub fn cfg_isomorphic(before: &MirFunction, after: &MirFunction) -> bool {
    if before.blocks.len() != after.blocks.len() {
        return false;
    }
    let count = before.blocks.len();
    let mut forward = vec![None; count];
    let mut backward = vec![None; count];
    let mut queue = VecDeque::new();
    let entry_before = before.entry.index();
    let entry_after = after.entry.index();
    if entry_before >= count || entry_after >= count {
        return false;
    }
    forward[entry_before] = Some(entry_after);
    backward[entry_after] = Some(entry_before);
    queue.push_back((entry_before, entry_after));
    while let Some((left, right)) = queue.pop_front() {
        let left_block = before.blocks.get(left);
        let right_block = after.blocks.get(right);
        let left_term = left_block.and_then(|block| block.terminator.as_ref());
        let right_term = right_block.and_then(|block| block.terminator.as_ref());
        if !same_kind(left_term, right_term) {
            return false;
        }
        let left_next = next_targets(left_term);
        let right_next = next_targets(right_term);
        if left_next.len() != right_next.len() {
            return false;
        }
        for (next_left, next_right) in left_next.into_iter().zip(right_next) {
            if next_left >= count || next_right >= count {
                return false;
            }
            match (forward[next_left], backward[next_right]) {
                (Some(mapped), Some(reverse)) if mapped == next_right && reverse == next_left => {}
                (None, None) => {
                    forward[next_left] = Some(next_right);
                    backward[next_right] = Some(next_left);
                    queue.push_back((next_left, next_right));
                }
                _ => return false,
            }
        }
    }
    forward.iter().all(Option::is_some)
}
