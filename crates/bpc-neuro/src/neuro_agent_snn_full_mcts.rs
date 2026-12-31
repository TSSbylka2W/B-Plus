use super::full::{advance_state, complete_source, FullDecode, GenState};
use super::full_beam::candidate_tokens;

const MCTS_SIMULATIONS: usize = 8;
const MCTS_EXPAND: usize = 3;

struct MctsNode {
    state: GenState,
    parent: usize,
    children: Vec<usize>,
    visits: u32,
    value: f64,
    expanded: bool,
    complete: bool,
}

fn expand_mcts(
    nodes: &mut Vec<MctsNode>,
    index: usize,
    ctx: &FullDecode<'_>,
    temperature: i64,
) {
    let Some(base) = nodes.get(index).map(|node| node.state.clone()) else {
        return;
    };
    if nodes.get(index).is_some_and(|node| node.expanded) {
        return;
    }
    if let Some(node) = nodes.get_mut(index) {
        node.expanded = true;
    }
    let candidates = candidate_tokens(ctx, &base, temperature, MCTS_EXPAND);
    for (token, piece, gain) in candidates {
        let mut next = base.clone();
        advance_state(&ctx.view, &mut next, token, &piece, gain);
        let complete = complete_source(&next.text, ctx.signature);
        let child_index = nodes.len();
        nodes.push(MctsNode {
            state: next,
            parent: index,
            children: Vec::new(),
            visits: 1,
            value: if complete { 1200.0 } else { 0.0 },
            expanded: false,
            complete,
        });
        if let Some(node) = nodes.get_mut(index) {
            node.children.push(child_index);
        }
    }
}

fn ucb_score(node: &MctsNode, parent_visits: u32) -> f64 {
    let visits = f64::from(node.visits.max(1));
    let mean = node.value / visits;
    let anchor = f64::from(parent_visits.max(1)).ln().max(0.0);
    1.4_f64.mul_add((anchor / visits).sqrt(), mean)
}

fn select_ucb(nodes: &[MctsNode], children: &[usize], parent_visits: u32) -> Option<usize> {
    children
        .iter()
        .copied()
        .filter_map(|child| {
            nodes
                .get(child)
                .map(|node| (child, ucb_score(node, parent_visits)))
        })
        .max_by(|left, right| {
            left.1
                .partial_cmp(&right.1)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(child, _)| child)
}

fn mcts_choose(ctx: &FullDecode<'_>, state: &GenState, temperature: i64) -> Option<GenState> {
    let mut nodes = vec![MctsNode {
        state: state.clone(),
        parent: 0,
        children: Vec::new(),
        visits: 0,
        value: 0.0,
        expanded: false,
        complete: false,
    }];
    for _simulation in 0..MCTS_SIMULATIONS {
        let mut current = 0_usize;
        let mut path = vec![0_usize];
        while let Some(node) = nodes.get(current) {
            if node.complete || node.expanded {
                if let Some(child) = select_ucb(&nodes, &node.children, node.visits) {
                    current = child;
                    path.push(current);
                    continue;
                }
                break;
            }
            expand_mcts(&mut nodes, current, ctx, temperature);
            let children = nodes.get(current).map(|node| node.children.clone());
            if let Some(first) = children.and_then(|list| list.first().copied()) {
                current = first;
                path.push(current);
            }
            break;
        }
        let leaf_value = nodes.get(current).map_or(0.0, |node| {
            let score = f64::from(i32::try_from(node.state.score).unwrap_or(0));
            let steps = f64::from(i32::try_from(node.state.steps).unwrap_or(0));
            steps.mul_add(12.0, score)
        });
        for &index in &path {
            if let Some(node) = nodes.get_mut(index) {
                node.visits = node.visits.saturating_add(1);
                node.value += leaf_value;
            }
        }
    }
    let root = nodes.first()?;
    let best = select_ucb(&nodes, &root.children, root.visits.max(1))?;
    nodes.get(best).map(|node| node.state.clone())
}

pub(super) fn mcts_decode(
    ctx: &FullDecode<'_>,
    initial: GenState,
    max_tokens: usize,
    temperature: i64,
) -> String {
    let mut state = initial;
    for _ in 0..max_tokens {
        if complete_source(&state.text, ctx.signature) {
            break;
        }
        let Some(next) = mcts_choose(ctx, &state, temperature) else {
            break;
        };
        if next.text == state.text {
            break;
        }
        state = next;
    }
    state.text
}
