use std::collections::BTreeSet;

pub(super) fn preds_of(
    order: &[usize],
    succs: &[Vec<usize>],
    reachable: &BTreeSet<usize>,
) -> Vec<Vec<usize>> {
    let mut preds = vec![Vec::new(); succs.len()];
    for &node in order {
        for &succ in &succs[node] {
            if reachable.contains(&succ) {
                preds[succ].push(node);
            }
        }
    }
    preds
}

pub(super) fn rpo(entry: usize, succs: &[Vec<usize>]) -> Vec<usize> {
    let n = succs.len();
    let mut visited = vec![false; n];
    let mut postorder = Vec::new();
    let mut stack = vec![(entry, 0usize)];
    visited[entry] = true;
    while let Some((node, index)) = stack.pop() {
        if let Some(&next) = succs.get(node).and_then(|list| list.get(index)) {
            stack.push((node, index + 1));
            if !visited[next] {
                visited[next] = true;
                stack.push((next, 0));
            }
        } else {
            postorder.push(node);
        }
    }
    postorder.reverse();
    postorder
}

pub(super) fn dominators(
    entry: usize,
    order: &[usize],
    preds: &[Vec<usize>],
    n: usize,
) -> Vec<BTreeSet<usize>> {
    let all: BTreeSet<usize> = order.iter().copied().collect();
    let mut dom = vec![BTreeSet::new(); n];
    for &node in order {
        dom[node] = if node == entry {
            BTreeSet::from([entry])
        } else {
            all.clone()
        };
    }
    loop {
        let mut changed = false;
        for &node in order {
            if node == entry {
                continue;
            }
            let mut next = all.clone();
            let mut first = true;
            for &pred in &preds[node] {
                if !all.contains(&pred) {
                    continue;
                }
                if first {
                    next.clone_from(&dom[pred]);
                    first = false;
                } else {
                    next = next.intersection(&dom[pred]).copied().collect();
                }
            }
            if first {
                next.clear();
            }
            next.insert(node);
            if next != dom[node] {
                dom[node] = next;
                changed = true;
            }
        }
        if !changed {
            return dom;
        }
    }
}

pub(super) fn postdominators(
    order: &[usize],
    succs: &[Vec<usize>],
    n: usize,
    reachable: &BTreeSet<usize>,
) -> Vec<BTreeSet<usize>> {
    let exit = n;
    let mut pdom = vec![BTreeSet::new(); n + 1];
    let all: BTreeSet<usize> = reachable
        .iter()
        .copied()
        .chain(std::iter::once(exit))
        .collect();
    for &node in order {
        pdom[node].clone_from(&all);
    }
    pdom[exit] = BTreeSet::from([exit]);
    loop {
        let mut changed = false;
        for &node in order.iter().rev() {
            let mut next = all.clone();
            let mut first = true;
            for &succ in &succs[node] {
                if !reachable.contains(&succ) {
                    continue;
                }
                if first {
                    next.clone_from(&pdom[succ]);
                    first = false;
                } else {
                    next = next.intersection(&pdom[succ]).copied().collect();
                }
            }
            if first {
                next = BTreeSet::from([exit]);
            }
            next.insert(node);
            if next != pdom[node] {
                pdom[node] = next;
                changed = true;
            }
        }
        if !changed {
            return pdom;
        }
    }
}

pub(super) fn immediate_postdom(node: usize, _n: usize, pdom: &[BTreeSet<usize>]) -> usize {
    let exit = pdom.len().saturating_sub(1);
    let strict: Vec<usize> = pdom
        .get(node)
        .map_or_default(|set| set.iter().copied().filter(|&item| item != node).collect());
    for &candidate in &strict {
        let dominates_all = strict.iter().all(|&other| {
            other == candidate || pdom.get(other).is_some_and(|set| set.contains(&candidate))
        });
        if dominates_all {
            return candidate;
        }
    }
    exit
}

pub(super) fn natural_loop(
    header: usize,
    latches: &[usize],
    preds: &[Vec<usize>],
) -> BTreeSet<usize> {
    let mut natural = BTreeSet::from([header]);
    let mut stack: Vec<usize> = latches.to_vec();
    while let Some(node) = stack.pop() {
        if !natural.insert(node) {
            continue;
        }
        if let Some(list) = preds.get(node) {
            for &pred in list {
                if pred != header {
                    stack.push(pred);
                }
            }
        }
    }
    natural
}
