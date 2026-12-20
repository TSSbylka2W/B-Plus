use crate::plan_graph::{PlanGraph, PlanState, build_plan_graph};
use bpc_diagnostics::{Diagnostic, Severity, Stage};
use bpc_parser::ast::{Expr, ExprKind, ItemKind, Literal, Program, StateMember, UnaryOp};

pub(super) fn plan_diagnostics(program: &Program, file: &str) -> Vec<Diagnostic> {
    let Some(graph) = build_plan_graph(program) else {
        return Vec::new();
    };
    let Some(initial) = graph.initial() else {
        return Vec::new();
    };
    let mut diagnostics = Vec::new();
    push_unreachable(&graph, initial, file, &mut diagnostics);
    push_dead_states(&graph, file, &mut diagnostics);
    push_always_cycles(&graph, file, &mut diagnostics);
    push_shadowed(&graph, file, &mut diagnostics);
    push_unhandled_fires(&graph, file, &mut diagnostics);
    push_invalid_timeouts(program, file, &mut diagnostics);
    diagnostics
}

fn push_invalid_timeouts(program: &Program, file: &str, diagnostics: &mut Vec<Diagnostic>) {
    for item in program.items() {
        let ItemKind::State(state) = &item.kind else {
            continue;
        };
        for member in &state.members {
            let StateMember::Transition(transition) = member else {
                continue;
            };
            let Some(timeout) = &transition.timeout else {
                continue;
            };
            let valid = timeout_literal(timeout).is_some_and(|ms| (1..=600_000).contains(&ms));
            if !valid {
                push(
                    diagnostics,
                    "E0467",
                    "state timeout must be a constant literal between 1 and 600000 milliseconds"
                        .to_owned(),
                    transition.span,
                    "use `timeout(N)` with a literal 1 <= N <= 600000",
                    file,
                );
            }
        }
    }
}

fn timeout_literal(expr: &Expr) -> Option<i64> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => text.replace('_', "").parse().ok(),
        ExprKind::Paren(inner) => timeout_literal(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => timeout_literal(operand).and_then(i64::checked_neg),
        _ => None,
    }
}

fn push_unreachable(
    graph: &PlanGraph,
    initial: &PlanState,
    file: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for state in graph.unreachable_states() {
        push(
            diagnostics,
            "E0454",
            format!(
                "state `{}` is unreachable from initial state `{}`",
                state.name, initial.name
            ),
            state.span,
            "add a transition into this state or remove the dead state",
            file,
        );
    }
}

fn push_dead_states(graph: &PlanGraph, file: &str, diagnostics: &mut Vec<Diagnostic>) {
    for state in graph.dead_states() {
        let help = format!(
            "add a transition or declare `final state {} {{ ... }}`",
            state.name
        );
        push(
            diagnostics,
            "E0455",
            format!(
                "state `{}` has no outgoing transitions and is not marked `final`",
                state.name
            ),
            state.span,
            &help,
            file,
        );
    }
}

fn push_always_cycles(graph: &PlanGraph, file: &str, diagnostics: &mut Vec<Diagnostic>) {
    for (state_index, transition) in graph.cyclic_always_transitions() {
        let (Some(state), Some(target)) = (
            graph.states.get(state_index),
            graph.states.get(transition.target),
        ) else {
            continue;
        };
        let message = if transition.target == state_index {
            format!(
                "state `{}` loops forever through an unguarded `always` transition",
                state.name
            )
        } else {
            format!(
                "unguarded `always` transition from `{}` to `{}` is part of a cycle",
                state.name, target.name
            )
        };
        push(
            diagnostics,
            "E0456",
            message,
            transition.span,
            "add a guard, a fallback event, or break the cycle",
            file,
        );
    }
}

fn push_shadowed(graph: &PlanGraph, file: &str, diagnostics: &mut Vec<Diagnostic>) {
    for (state_index, transition) in graph.shadowed_transitions() {
        let Some(state) = graph.states.get(state_index) else {
            continue;
        };
        push(
            diagnostics,
            "E0457",
            format!(
                "transition `{}` in state `{}` is shadowed by an earlier unguarded transition",
                transition.event, state.name
            ),
            transition.span,
            "reorder the transitions, guard the earlier one, or remove the redundant transition",
            file,
        );
    }
}

fn push_unhandled_fires(graph: &PlanGraph, file: &str, diagnostics: &mut Vec<Diagnostic>) {
    for fire in &graph.fires {
        if fire.event == "stdin" {
            continue;
        }
        let (handled_any, handled_reachable) = handler_reachability(graph, &fire.event);
        if handled_reachable {
            continue;
        }
        let (message, help) = if handled_any {
            (
                format!(
                    "fire event `{}` is only handled in unreachable states",
                    fire.event
                ),
                "make a handling state reachable or remove the `fire`".to_owned(),
            )
        } else {
            (
                format!(
                    "fire event `{}` has no `on` handler in any reachable state",
                    fire.event
                ),
                format!(
                    "add an `on {} -> ...` handler in a reachable state or remove the `fire`",
                    fire.event
                ),
            )
        };
        push(diagnostics, "E0459", message, fire.span, &help, file);
    }
}

fn handler_reachability(graph: &PlanGraph, event: &str) -> (bool, bool) {
    let mut handled_any = false;
    let mut handled_reachable = false;
    for state in &graph.states {
        for transition in &state.transitions {
            if transition.event == event {
                handled_any = true;
                handled_reachable |= state.reachable;
            }
        }
    }
    (handled_any, handled_reachable)
}

fn push(
    diagnostics: &mut Vec<Diagnostic>,
    code: &str,
    message: String,
    span: bpc_diagnostics::ByteSpan,
    help: &str,
    file: &str,
) {
    let Ok(diagnostic) = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message)
    else {
        return;
    };
    diagnostics.push(
        diagnostic
            .with_file(file.to_owned())
            .with_span(span)
            .with_help(help),
    );
}

#[cfg(test)]
mod tests {
    use super::plan_diagnostics;
    use bpc_parser::parse_program;

    fn ids(source: &str) -> Vec<String> {
        match parse_program(source, "test.bplus") {
            Ok(program) => plan_diagnostics(&program, "test.bplus")
                .iter()
                .map(|diagnostic| diagnostic.id().to_owned())
                .collect(),
            Err(error) => panic!("parse failed: {error:?}"),
        }
    }

    fn accepts(source: &str) {
        assert_eq!(ids(source), Vec::<String>::new());
    }

    #[test]
    fn accepts_reachable_final_plans() {
        accepts("state A { on go -> B } final state B { }");
        accepts("state A { on go -> B } state B { on back -> A }");
        accepts("fn main() { print_i64(1) }");
    }

    #[test]
    fn flags_unreachable_and_dead_states_in_order() {
        assert_eq!(
            ids("state A { on go -> B } final state B { } state C { on a -> A }"),
            ["E0454"]
        );
        assert_eq!(ids("state A { }"), ["E0455"]);
        let both = ids("state A { on go -> Self } state B { } state C { on go -> C }");
        assert_eq!(both, ["E0454", "E0454"]);
    }

    #[test]
    fn flags_unconditional_always_cycles() {
        assert_eq!(
            ids("state A { always -> B } state B { always -> A }"),
            ["E0456", "E0456"]
        );
        accepts("state A { always [true] -> A }");
        accepts("state A { always -> B } final state B { }");
    }

    #[test]
    fn flags_shadowed_transitions() {
        assert_eq!(
            ids("state A { on go -> B on go -> A } final state B { on back -> A }"),
            ["E0457"]
        );
        accepts("state A { on go [true] -> B on go -> B } final state B { }");
    }

    #[test]
    fn flags_fires_without_reachable_handlers() {
        assert_eq!(ids("state A { on go -> A } fire missing"), ["E0459"]);
        assert_eq!(
            ids("state A { on go -> A } state B { on later -> B } fire later"),
            ["E0454", "E0459"]
        );
        accepts("state A { on open -> A } fire stdin");
        accepts("state A { on go -> A } fire go");
    }

    #[test]
    fn validates_state_timeouts() {
        accepts("state A { timeout(100) -> B } final state B { }");
        accepts("state A { always [true] -> Self timeout(600000) -> A }");
        assert_eq!(ids("state A { timeout(0) -> Self }"), ["E0467"]);
        assert_eq!(ids("state A { timeout(-5) -> Self }"), ["E0467"]);
        assert_eq!(ids("state A { timeout(600001) -> Self }"), ["E0467"]);
        assert_eq!(
            ids("state A { var ms: i64 = 5 timeout(ms) -> Self }"),
            ["E0467"]
        );
    }
}
