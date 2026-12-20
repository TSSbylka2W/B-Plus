use crate::check_strict;
use crate::plan_graph::build_plan_graph;
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn codes(source: &str) -> Vec<String> {
    let program = match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    };
    let resolution = match resolve_program(&program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(&program, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("type check failed: {:?}", error.diagnostics()),
    };
    match check_strict(&program, &resolution, &checked, "test.bplus") {
        Ok(()) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| format!("{}: {}", diagnostic.id(), diagnostic.message()))
            .collect(),
    }
}

fn accepts(source: &str) {
    let found = codes(source);
    assert!(found.is_empty(), "expected clean check, got {found:?}");
}

fn rejects(source: &str, expected: &str) {
    let found = codes(source);
    assert!(
        found.iter().any(|line| line.starts_with(expected)),
        "expected {expected}, got {found:?}"
    );
}

#[test]
fn accepts_reachable_states_and_final_terminals() {
    accepts(
        "state Locked { on open -> Opened } \
         final state Opened { on close -> Locked }",
    );
    accepts("state Idle { on tick -> Self }");
    accepts("final state Done { }");
}

#[test]
fn rejects_unreachable_state() {
    rejects(
        "state Idle { on go -> Running } \
         state Running { on stop -> Idle } \
         state Ghost { on go -> Idle }",
        "E0454",
    );
}

#[test]
fn rejects_non_final_state_without_transitions() {
    rejects("state Idle { on go -> Stuck } state Stuck { }", "E0455");
    rejects("final state A { } state B { on go -> A }", "E0454");
}

#[test]
fn guards_still_count_as_transitions() {
    accepts(
        "state Locked { on open [false] -> Broken on knock [true] -> Opened } \
         final state Broken { } \
         state Opened { on close -> Locked }",
    );
}

#[test]
fn unreachable_dead_state_reports_only_reachability() {
    let found = codes(
        "state Idle { on go -> Idle } \
         state Ghost { } \
         state Phantom { on go -> Ghost }",
    );
    assert_eq!(
        found
            .iter()
            .filter(|line| line.starts_with("E0454"))
            .count(),
        2,
        "{found:?}"
    );
    assert!(
        !found.iter().any(|line| line.starts_with("E0455")),
        "{found:?}"
    );
}

#[test]
fn self_only_state_is_not_dead() {
    let found = codes("state Loop { on tick -> Self }");
    assert!(found.is_empty(), "{found:?}");
}

fn plan_graph(source: &str) -> crate::PlanGraph {
    let program = match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {error:?}"),
    };
    build_plan_graph(&program).unwrap_or_else(|| panic!("expected plan states"))
}

#[test]
fn finds_unguarded_always_cycles_only() {
    let plan = plan_graph(
        "state A { always -> B } state B { always -> A on stop -> C } final state C { }",
    );
    let cyclic: Vec<&str> = plan
        .cyclic_always_transitions()
        .iter()
        .filter_map(|(state, _)| plan.states.get(*state).map(|item| item.name.as_str()))
        .collect();
    assert_eq!(cyclic, ["A", "B"]);
    let plan = plan_graph("state A { always -> A always -> Self }");
    assert_eq!(plan.cyclic_always_transitions().len(), 1);
    let guarded = plan_graph("state A { always [true] -> A }");
    assert_eq!(guarded.cyclic_always_transitions().len(), 0);
    let plan = plan_graph("final state A { } state B { always -> A }");
    assert_eq!(plan.cyclic_always_transitions().len(), 0);
}

#[test]
fn treats_timeout_transitions_as_state_edges() {
    let plan = plan_graph("state A { timeout(5) -> B } final state B { }");
    assert!(plan.states[1].reachable);
    assert!(plan.states[0].transitions[0].timed);
    assert!(!plan.states[0].transitions[0].guarded);
    let many = plan_graph(
        "state A { timeout(5) -> B timeout(10) -> C } final state B { } final state C { }",
    );
    assert_eq!(many.shadowed_transitions().len(), 0);
    rejects("state A { timeout(5) -> B } state B { }", "E0455");
}

#[test]
fn finds_transitions_shadowed_by_earlier_unguarded_events() {
    let plan = plan_graph(
        "state A { on go [true] -> B on go -> C on go -> B } \
         state B { on go -> A } final state C { }",
    );
    assert_eq!(plan.shadowed_transitions().len(), 1);
    let plan = plan_graph("state A { on go [true] -> B on go -> B } final state B { }");
    assert_eq!(plan.shadowed_transitions().len(), 0);
}

#[test]
fn rejects_unguarded_always_cycles() {
    rejects("state A { always -> Self }", "E0456");
    rejects("state A { always -> B } state B { always -> A }", "E0456");
    accepts("state A { always [true] -> Self }");
    accepts("state A { always -> B } final state B { }");
}

#[test]
fn rejects_shadowed_transitions() {
    rejects(
        "state A { on go -> B on go -> A } final state B { on back -> A } fire go",
        "E0457",
    );
    rejects("state A { always -> A always [true] -> A }", "E0457");
    accepts("state A { on go [true] -> B on go -> A } final state B { on back -> A } fire go");
}

#[test]
fn rejects_impure_guards() {
    rejects(
        "fn bump() -> bool { print_i64(1) return true } \
         state A { on go [bump()] -> Self } fire go",
        "E0458",
    );
    rejects(
        "fn inner() -> bool { print_i64(1) return true } \
         fn outer() -> bool { return inner() } \
         state A { on go [outer()] -> Self } fire go",
        "E0458",
    );
    rejects(
        "fn bump(x: &mut i64) -> bool { *x += 1 return *x > 0 } \
         state A { var n: i64 = 0 on go [bump(&mut n)] -> Self } fire go",
        "E0458",
    );
    rejects(
        "var G: i64 = 1 state A { on go [G > 0] -> Self } fire go",
        "E0458",
    );
    rejects(
        "state A { on go [mem_copy(0, 0, 0) == 0] -> Self } fire go",
        "E0458",
    );
    accepts(
        "fn positive(x: i64) -> bool { var y: i64 = x if y > 0 { y += 1 } return y > 0 } \
         state A { var n: i64 = 1 on go [positive(n)] -> Self } fire go",
    );
    accepts("state A { var n: i64 = 0 on go [n < 3 && atomic_load(n) >= 0] -> Self } fire go");
}

#[test]
fn rejects_fires_without_reachable_handlers() {
    rejects(
        "fn missing() { } state A { on go -> Self } fire missing",
        "E0459",
    );
    rejects(
        "state A { on go -> Self } state B { on later -> B } fire later",
        "E0459",
    );
    accepts("state A { on open -> Self } fire stdin");
    accepts("state A { on go -> Self } fire go");
}
