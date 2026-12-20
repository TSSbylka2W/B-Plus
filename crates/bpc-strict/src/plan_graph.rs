use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{ItemKind, Program, StateItem, StateMember};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanTransition {
    pub event: String,
    pub target: usize,
    pub guarded: bool,
    pub timed: bool,
    pub span: ByteSpan,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanFire {
    pub event: String,
    pub span: ByteSpan,
    pub args: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanState {
    pub name: String,
    pub final_state: bool,
    pub span: ByteSpan,
    pub transitions: Vec<PlanTransition>,
    pub reachable: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanGraph {
    pub states: Vec<PlanState>,
    pub fires: Vec<PlanFire>,
}

impl PlanGraph {
    pub fn initial(&self) -> Option<&PlanState> {
        self.states.first()
    }

    pub fn unreachable_states(&self) -> impl Iterator<Item = &PlanState> {
        self.states
            .iter()
            .enumerate()
            .filter(|(index, state)| *index > 0 && !state.reachable)
            .map(|(_, state)| state)
    }

    pub fn dead_states(&self) -> impl Iterator<Item = &PlanState> {
        self.states
            .iter()
            .filter(|state| state.reachable && !state.final_state && state.transitions.is_empty())
    }

    pub fn cyclic_always_transitions(&self) -> Vec<(usize, &PlanTransition)> {
        let mut adjacency = vec![Vec::new(); self.states.len()];
        let mut active_edges: Vec<Vec<(usize, &PlanTransition)>> =
            vec![Vec::new(); self.states.len()];
        for (index, state) in self.states.iter().enumerate() {
            if !state.reachable {
                continue;
            }
            let mut blocking = BTreeSet::new();
            for transition in &state.transitions {
                if blocking.contains(transition.event.as_str()) {
                    continue;
                }
                if !transition.guarded {
                    blocking.insert(transition.event.as_str());
                }
                if transition.event == "always" && !transition.guarded {
                    adjacency[index].push(transition.target);
                    active_edges[index].push((transition.target, transition));
                }
            }
        }
        let mut cyclic = Vec::new();
        for (index, edges) in active_edges.iter().enumerate() {
            for (target, transition) in edges {
                if can_reach(&adjacency, *target, index) {
                    cyclic.push((index, *transition));
                }
            }
        }
        cyclic
    }

    pub fn shadowed_transitions(&self) -> Vec<(usize, &PlanTransition)> {
        let mut shadowed = Vec::new();
        for (index, state) in self.states.iter().enumerate() {
            if !state.reachable {
                continue;
            }
            let mut blocking = BTreeSet::new();
            for transition in &state.transitions {
                if blocking.contains(transition.event.as_str()) {
                    shadowed.push((index, transition));
                } else if !transition.guarded && !transition.timed {
                    blocking.insert(transition.event.as_str());
                }
            }
        }
        shadowed
    }
}

fn can_reach(adjacency: &[Vec<usize>], start: usize, goal: usize) -> bool {
    let mut stack = vec![start];
    let mut seen = vec![false; adjacency.len()];
    while let Some(node) = stack.pop() {
        if node == goal {
            return true;
        }
        let Some(visited) = seen.get_mut(node) else {
            continue;
        };
        if *visited {
            continue;
        }
        *visited = true;
        if let Some(next) = adjacency.get(node) {
            stack.extend(next.iter().copied());
        }
    }
    false
}

pub fn build_plan_graph(program: &Program) -> Option<PlanGraph> {
    let declared: Vec<(&StateItem, ByteSpan)> = program
        .items()
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::State(state) => Some((state, item.span)),
            _ => None,
        })
        .collect();
    if declared.is_empty() {
        return None;
    }
    let mut indices: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, (state, _)) in declared.iter().enumerate() {
        indices.entry(state.name.as_str()).or_insert(index);
    }
    let mut states = Vec::with_capacity(declared.len());
    for (index, (state, span)) in declared.iter().enumerate() {
        states.push(PlanState {
            name: state.name.clone(),
            final_state: state.final_state,
            span: *span,
            transitions: collect_transitions(state, index, &indices),
            reachable: false,
        });
    }
    mark_reachable(&mut states);
    let fires = program
        .items()
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Fire(fire) => Some(PlanFire {
                event: fire.event.clone(),
                span: item.span,
                args: fire.args.len(),
            }),
            _ => None,
        })
        .collect();
    Some(PlanGraph { states, fires })
}

fn collect_transitions(
    state: &StateItem,
    current: usize,
    indices: &BTreeMap<&str, usize>,
) -> Vec<PlanTransition> {
    let mut transitions = Vec::new();
    for member in &state.members {
        let StateMember::Transition(transition) = member else {
            continue;
        };
        let target = if transition.target == "Self" {
            Some(current)
        } else {
            indices.get(transition.target.as_str()).copied()
        };
        let Some(target) = target else {
            continue;
        };
        transitions.push(PlanTransition {
            event: transition.event.clone(),
            target,
            guarded: transition.guard.is_some(),
            timed: transition.timeout.is_some(),
            span: transition.span,
        });
    }
    transitions
}

fn mark_reachable(states: &mut [PlanState]) {
    let mut stack = vec![0_usize];
    while let Some(index) = stack.pop() {
        let targets: Vec<usize> = {
            let Some(state) = states.get_mut(index) else {
                continue;
            };
            if state.reachable {
                continue;
            }
            state.reachable = true;
            state
                .transitions
                .iter()
                .map(|transition| transition.target)
                .collect()
        };
        for target in targets {
            if states.get(target).is_some_and(|state| !state.reachable) {
                stack.push(target);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PlanGraph, build_plan_graph};
    use bpc_parser::parse_program;

    fn graph(source: &str) -> PlanGraph {
        let program = match parse_program(source, "test.bplus") {
            Ok(program) => program,
            Err(error) => panic!("parse failed: {error:?}"),
        };
        build_plan_graph(&program).unwrap_or_else(|| panic!("expected plan states"))
    }

    #[test]
    fn marks_self_and_always_edges_reachable() {
        let plan = graph(
            "state A { on go -> Self always [ready] -> B } final state B { } state C { on back -> A }",
        );
        assert_eq!(plan.states.len(), 3);
        assert!(plan.states[0].reachable);
        assert!(plan.states[1].reachable);
        assert!(!plan.states[2].reachable);
        assert_eq!(plan.states[0].transitions.len(), 2);
        assert!(!plan.states[0].transitions[0].guarded);
        assert_eq!(plan.states[0].transitions[0].target, 0);
        assert_eq!(plan.states[0].transitions[1].event, "always");
        assert!(plan.states[0].transitions[1].guarded);
    }

    #[test]
    fn reports_unreachable_and_dead_states() {
        let plan = graph("state A { on go -> Self } state B { } final state C { }");
        let unreachable = plan.unreachable_states().map(|state| state.name.as_str());
        assert!(unreachable.eq(["B", "C"]));
        let dead = plan.dead_states().map(|state| state.name.as_str());
        assert_eq!(dead.count(), 0);
        let plan = graph("state A { on go -> Self } final state B { on a -> Self }");
        assert_eq!(plan.unreachable_states().count(), 1);
        let plan = graph("state A { } state B { on a -> A }");
        assert_eq!(plan.dead_states().count(), 1);
        let plan = graph("final state A { }");
        assert_eq!(plan.dead_states().count(), 0);
    }

    #[test]
    fn collects_fires_in_order_with_spans() {
        let plan = graph("state A { on go -> Self } fire go fire stop");
        let events: Vec<&str> = plan.fires.iter().map(|fire| fire.event.as_str()).collect();
        assert_eq!(events, ["go", "stop"]);
        assert!(
            plan.fires
                .iter()
                .all(|fire| fire.span.end() > fire.span.start())
        );
        assert!(
            build_plan_graph(&match parse_program("fn main() { }", "test.bplus") {
                Ok(program) => program,
                Err(error) => panic!("parse failed: {error:?}"),
            })
            .is_none()
        );
    }
}
