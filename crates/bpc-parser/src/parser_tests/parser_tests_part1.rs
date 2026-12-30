use super::*;
#[test]
pub fn parses_timeout_state_transitions() {
    let source = "state Wait { timeout(250) -> Done timeout(500) [ready] -> Self { print_i64(1) } } final state Done { }";
    let program = parse_program(source, "timeout.bplus").expect("parse");
    let ItemKind::State(state) = &program.items()[0].kind else {
        panic!("expected state");
    };
    let StateMember::Transition(first) = &state.members[0] else {
        panic!("expected transition");
    };
    assert_eq!(first.event, "timeout");
    assert!(first.timeout.is_some());
    assert!(first.guard.is_none());
    let StateMember::Transition(second) = &state.members[1] else {
        panic!("expected transition");
    };
    assert!(second.timeout.is_some());
    assert!(second.guard.is_some());
    assert!(second.body.is_some());
}

#[test]
pub fn parses_array_repeat_and_empty_array() {
    let program = parse_ok(
        "fn main() { var xs: [4]i64 = [7; 4]; let ys: [0]i64 = []; print_i64(xs[0] + ys[0]) }",
    );
    let ItemKind::Function(main) = &program.items()[0].kind else {
        panic!("expected function");
    };
    let StmtKind::Let(first) = &main.body.statements[0].kind else {
        panic!("expected let");
    };
    let init = first.init.as_ref().expect("initializer");
    let ExprKind::ArrayRepeat { element, count } = &init.kind else {
        panic!("expected array repeat");
    };
    assert_eq!(*count, 4);
    assert!(matches!(element.kind, ExprKind::Literal(_)));
    let StmtKind::Let(second) = &main.body.statements[1].kind else {
        panic!("expected let");
    };
    let init = second.init.as_ref().expect("initializer");
    assert!(matches!(&init.kind, ExprKind::Array(elements) if elements.is_empty()));
}
