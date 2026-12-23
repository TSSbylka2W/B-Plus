use crate::{
    Algebra, AxiomDb, EGraph, deduce, optimize_expr, parse_expr_text, render_expr,
    substitute_call_site, substitute_source_call_site, verify_program_text,
};
use bpc_parser::ast::{Expr, TypeExpr};

const AXIOM_SOURCE: &str = "#[total]\n\
fn inc(x: i64) -> i64 requires(x >= 0) ensures(result == x + 1) { return x + 1 }\n\
#[total]\n\
fn dbl(y: i64) -> i64 requires(y > 0) ensures(result == y * 2) { return y * 2 }\n\
#[total]\n\
fn trim(z: i64) -> i64 requires(z >= 0) ensures(result == z - 3) { return z - 3 }\n\
fn plain(x: i64) -> i64 ensures(result == x) { return x }\n\
#[total]\n\
fn unconstrained(x: i64) -> i64 { return x }\n";

const SITE_SOURCE: &str = "fn inc(x: i64) -> i64 { return x + 1 }\n\
fn target(x: i64) -> i64 { return inc(5) + inc(x) }\n\
fn main() { print_i64(target(1)) }\n";

fn param(name: &str) -> crate::AxiomParam {
    crate::AxiomParam {
        name: name.to_owned(),
        ty: TypeExpr::Named("i64".to_owned()),
    }
}

fn parse(text: &str) -> Expr {
    let Some(expr) = parse_expr_text(text) else {
        panic!("cannot parse `{text}`");
    };
    expr
}

#[test]
fn ring_egraph_collapses_constants_and_shifts() {
    let input = parse("((x + 1) + 2) * 8 + 0");
    let Some((optimized, cost)) = optimize_expr(&input, Algebra::Ring) else {
        panic!("optimization failed");
    };
    let rendered = render_expr(&optimized);
    assert!(rendered.contains("<<"), "expected shift, got {rendered}");
    assert!(cost <= 2, "unexpected cost {cost} for {rendered}");
}

#[test]
fn ring_egraph_folds_constants_and_identities() {
    let folded = parse("(2 + 3) * 4 - 5");
    let Some((optimized, cost)) = optimize_expr(&folded, Algebra::Ring) else {
        panic!("optimization failed");
    };
    assert_eq!(render_expr(&optimized), "15");
    assert_eq!(cost, 0);
    let shift = parse("(x << 2) << 3");
    let Some((optimized, _)) = optimize_expr(&shift, Algebra::Ring) else {
        panic!("optimization failed");
    };
    assert_eq!(render_expr(&optimized), "(x << 5)");
}

#[test]
fn tropical_egraph_factors_shared_terms() {
    let input = parse("(x * 3) + (y * 3)");
    let Some((optimized, cost)) = optimize_expr(&input, Algebra::Tropical) else {
        panic!("optimization failed");
    };
    let rendered = render_expr(&optimized);
    assert!(
        rendered.contains("max_i64(x, y)"),
        "expected factoring, got {rendered}"
    );
    assert!(cost <= 2, "unexpected cost {cost}");
    let constants = parse("2 * 3 + 4 * 3");
    let Some((folded, _)) = optimize_expr(&constants, Algebra::Tropical) else {
        panic!("optimization failed");
    };
    assert_eq!(render_expr(&folded), "7");
}

#[test]
fn egraph_counts_classes() {
    let mut graph = EGraph::new(Algebra::Ring);
    let Some(_) = graph.add_expr(&parse("x + 0")) else {
        panic!("lowering failed");
    };
    graph.saturate();
    assert!(graph.class_count() >= 2);
}

#[test]
fn axiom_db_collects_total_contracts_and_roundtrips() {
    let db = match AxiomDb::collect_source(AXIOM_SOURCE, "axioms.bplus") {
        Ok(db) => db,
        Err(error) => panic!("collect failed: {error}"),
    };
    assert_eq!(db.len(), 3);
    assert!(db.get("plain").is_none());
    assert!(db.get("unconstrained").is_none());
    let Some(inc) = db.get("inc") else {
        panic!("missing inc");
    };
    assert_eq!(inc.params.len(), 1);
    assert_eq!(inc.requires.len(), 1);
    assert_eq!(inc.ensures.len(), 1);
    let text = db.to_text();
    let roundtrip = match AxiomDb::from_text(&text) {
        Ok(db) => db,
        Err(error) => panic!("roundtrip failed: {error}\n{text}"),
    };
    assert_eq!(roundtrip.len(), db.len());
    assert_eq!(roundtrip.to_text(), text);
}

#[test]
fn deduce_composes_three_axioms_and_verifies() {
    let db = match AxiomDb::collect_source(AXIOM_SOURCE, "axioms.bplus") {
        Ok(db) => db,
        Err(error) => panic!("collect failed: {error}"),
    };
    let requires = vec![parse("x >= 0")];
    let goal = parse("result == ((x + 1) * 2) - 3");
    let Some(deduction) = deduce(&db, &[param("x")], &requires, &goal) else {
        panic!("deduction failed");
    };
    assert_eq!(deduction.steps.len(), 3);
    let names: Vec<&str> = deduction
        .steps
        .iter()
        .map(|step| step.axiom.as_str())
        .collect();
    assert_eq!(names, vec!["inc", "dbl", "trim"]);
    assert!(render_expr(&deduction.term).contains("trim"));
    assert!(render_expr(&deduction.body).contains("<<"));
}

#[test]
fn deduce_rejects_unproven_requirements_and_goals() {
    let db = match AxiomDb::collect_source(AXIOM_SOURCE, "axioms.bplus") {
        Ok(db) => db,
        Err(error) => panic!("collect failed: {error}"),
    };
    let goal = parse("result == ((x + 1) * 2) - 3");
    assert!(deduce(&db, &[param("x")], &[], &goal).is_none());
    let other = parse("result == x * 99");
    assert!(deduce(&db, &[param("x")], &[parse("x >= 0")], &other).is_none());
}

#[test]
fn verify_program_rejects_invalid_and_accepts_valid() {
    assert!(verify_program_text("fn f() -> i64 { return 1 }").is_ok());
    assert!(verify_program_text("fn f() -> i64 { return true }").is_err());
    assert!(verify_program_text("not a program").is_err());
}

#[test]
fn call_site_substitution_replaces_calls_with_arguments() {
    let program = match bpc_parser::parse_program(SITE_SOURCE, "site.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {error}"),
    };
    let replacement = parse("x + 0");
    let (rewritten, count) = substitute_call_site(&program, "inc", &replacement, &["x".to_owned()]);
    assert_eq!(count, 2);
    let probe = parse("x");
    let (_, remaining) = substitute_call_site(&rewritten, "inc", &probe, &["x".to_owned()]);
    assert_eq!(remaining, 0);
}

#[test]
fn source_call_site_substitution_handles_nested_calls_and_all_positions() {
    let source = "fn inc(x: i64) -> i64 { return x + 0 }\n\
        fn target(x: i64) -> i64 {\n\
        let v: i64 = if inc(inc(x)) > 0 { inc(x) } else { inc(1) }\n\
        let xs: [2]i64 = [inc(2), inc(3)]\n\
        return v + xs[0]\n\
        }\n\
        fn main() { print_i64(target(1)) }\n";
    let replacement = parse("x + 0");
    let (rewritten, count) = match substitute_source_call_site(
        source,
        "inc",
        &replacement,
        &["x".to_owned()],
    ) {
        Ok(result) => result,
        Err(error) => panic!("rewrite failed: {error}"),
    };
    assert_eq!(count, 6);
    assert_eq!(rewritten.matches("inc(").count(), 1, "{rewritten}");
    assert!(rewritten.contains("((x + 0) + 0)"), "{rewritten}");
    assert!(rewritten.contains("(1 + 0)"), "{rewritten}");
    assert!(rewritten.contains("(2 + 0)"), "{rewritten}");
    assert!(rewritten.contains("(3 + 0)"), "{rewritten}");
    let parsed = match bpc_parser::parse_program(&rewritten, "rewritten.bplus") {
        Ok(program) => program,
        Err(error) => panic!("rewritten program does not parse: {error}"),
    };
    assert_eq!(parsed.items().len(), 3);
}
