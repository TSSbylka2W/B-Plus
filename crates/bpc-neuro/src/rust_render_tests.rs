use crate::bottom_up_plan::plan_micro_steps;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::{default_literal_rust, header_line};
use crate::neuro_agent_filter::select_top;
use crate::neuro_agent_ir::{FlowBlock, FlowIr, IrExpr, IrStmt};
use crate::neuro_agent_ir_codegen::ir_candidates;
use crate::neuro_agent_plan::plan_task;
use crate::verify_pool_types::CodeLanguage;
use std::collections::{BTreeMap, BTreeSet};

fn rust_task(signature: &str, spec: &str) -> AgentTask {
    AgentTask::new(CodeLanguage::Rust, "src/phase2/probe.rs", signature).with_spec(spec)
}

#[test]
fn renders_rust_branch_ir_with_pub_fn_and_return() {
    let task = rust_task(
        "pub fn sat_add_bounded(value: i64, delta: i64) -> i64",
        "let sum = value + delta, if sum > 1000 return 1000, if sum < -1000 return -1000, return sum",
    );
    let plan = plan_task(&task, "");
    let candidates = ir_candidates(&task, &plan);
    assert_eq!(candidates.len(), 1);
    let source = candidates.first().map_or("", String::as_str);
    assert!(
        source.contains("pub fn sat_add_bounded(value: i64, delta: i64) -> i64"),
        "{source}"
    );
    assert!(source.contains("let sum: i64 = value + delta;"), "{source}");
    assert!(source.contains("if sum > GUARD_VALUE_1000 {"), "{source}");
    assert!(source.contains("return GUARD_VALUE_1000;"), "{source}");
    assert!(source.contains("\n    sum\n}"), "{source}");
}

#[test]
fn renders_rust_loop_var_and_tail_expression() {
    let task = rust_task(
        "pub fn sum_to(limit: i64) -> i64",
        "sum all numbers in a loop up to limit",
    );
    let plan = plan_task(&task, "");
    let candidates = ir_candidates(&task, &plan);
    assert_eq!(candidates.len(), 1);
    let source = candidates.first().map_or("", String::as_str);
    assert!(source.contains("pub fn sum_to(limit: i64) -> i64"));
    assert!(source.contains("let mut total: i64 = 0;"));
    assert!(source.contains("for index in 0..limit {"));
    assert!(source.contains("total += index + 1;"));
    assert!(source.contains("if limit <= 0 {"));
    assert!(source.contains("\n    total\n}"));
}

#[test]
fn renders_rust_globals_as_atomic_helpers() {
    let task = rust_task(
        "pub fn bump(op: i64, value: i64) -> i64",
        "Global state TOTAL initially 0. Bump when op < 1: TOTAL = TOTAL + value, result is TOTAL.",
    );
    let plan = plan_task(&task, "");
    assert!(plan.ir.explicit_rules > 0);
    let candidates = ir_candidates(&task, &plan);
    assert_eq!(candidates.len(), 1);
    let source = candidates.first().map_or("", String::as_str);
    assert!(source.contains("static TOTAL: std::sync::atomic::AtomicI64"));
    assert!(source.contains("fn __bpc_TOTAL_load() -> i64"));
    assert!(source.contains("fn __bpc_TOTAL_store(value: i64)"));
    assert!(source.contains("__bpc_TOTAL_load()"));
    assert!(source.contains("__bpc_TOTAL_store("));
    assert!(!source.contains("var TOTAL"));
}

#[test]
fn filter_rejects_trivial_rust_stubs_for_loop_tasks() {
    let task = rust_task(
        "pub fn collect(values: &[i64]) -> Vec<i64>",
        "collect values into a result using a loop",
    );
    let plan = plan_task(&task, "");
    let sources = vec![
        "pub fn collect(values: &[i64]) -> Vec<i64> {\n    Vec::new()\n}\n".to_owned(),
        "pub fn collect(values: &[i64]) -> Vec<i64> {\n    values\n}\n".to_owned(),
        "pub fn collect(values: &[i64]) -> Vec<i64> {\n    0\n}\n".to_owned(),
        "pub fn collect(values: &[i64]) -> Vec<i64> {\n    let mut out: Vec<i64> = Vec::new();\n    for item in values {\n        out.push(*item);\n    }\n    out\n}\n".to_owned(),
    ];
    let filtered = select_top(&task, &plan, sources, 16);
    assert_eq!(filtered.len(), 1);
    assert!(filtered[0].contains("for item in values"));
    let stubs = vec![
        "pub fn collect(values: &[i64]) -> Vec<i64> {\n    Vec::new()\n}\n".to_owned(),
        "pub fn collect(values: &[i64]) -> Vec<i64> {\n    values\n}\n".to_owned(),
    ];
    let none = select_top(&task, &plan, stubs, 16);
    assert_eq!(none.len(), 2);
    assert!(none.iter().any(|item| item.contains("Vec::new()")));
    assert!(none.iter().any(|item| item.contains("values")));
}

#[test]
fn filter_blocks_none_stub_and_allows_helper_delegation() {
    let task = rust_task(
        "pub fn parse_flag(input: &str) -> Option<i64>",
        "parse input in a loop",
    );
    let plan = plan_task(&task, "");
    let stubs = vec!["pub fn parse_flag(input: &str) -> Option<i64> {\n    None\n}\n".to_owned()];
    let fallback = select_top(&task, &plan, stubs, 16);
    assert_eq!(fallback.len(), 1);
    assert!(fallback[0].contains("None"));
    let delegated = "pub fn parse_flag(input: &str) -> Option<i64> {\n    helper(input)\n}\n\nfn helper(input: &str) -> Option<i64> {\n    if input.is_empty() {\n        return None;\n    }\n    Some(1)\n}\n";
    assert_eq!(
        select_top(&task, &plan, vec![delegated.to_owned()], 16).len(),
        1
    );
}

#[test]
fn bottom_up_branch_preserves_rust_signatures() {
    let task = rust_task(
        "pub fn gate(mode: i64, pulse: i64) -> i64",
        "if mode == 0 return pulse & 1, if mode == 1 return 2, if mode == 2 return 3, return 0",
    );
    let steps = plan_micro_steps(&task);
    assert_eq!(steps.len(), 2);
    assert!(steps[0].signature.starts_with("pub fn gate_step1("));
    assert!(steps[1].signature.starts_with("pub fn gate_step2("));
    assert!(steps[1].spec.contains("otherwise return 0"));
}

#[test]
fn rust_default_literals_and_header_cover_public_syntax() {
    assert_eq!(default_literal_rust("Vec<i64>"), "Vec::new()");
    assert_eq!(default_literal_rust("Option<i64>"), "None");
    assert_eq!(
        default_literal_rust("Result<Vec<i64>, String>"),
        "Ok(Vec::new())"
    );
    assert_eq!(default_literal_rust("[i64; 4]"), "[0; 4]");
    assert_eq!(default_literal_rust("i64"), "0");
    let task = AgentTask::new(
        CodeLanguage::Rust,
        "src/probe.rs",
        "fn plain(value: i64) -> i64",
    );
    assert_eq!(header_line(&task), "pub fn plain(value: i64) -> i64");
}

#[test]
fn parses_rust_slice_method_cast_and_option_expressions() {
    let cases = [
        ("data[index] == 0", "data[index] == 0"),
        ("values.get(index)", "values.get(index)"),
        ("out.push(*item)", "out.push(*item)"),
        ("byte as u32", "byte as u32"),
        ("Some(result)", "Some(result)"),
        ("Ok(total)", "Ok(total)"),
        ("None", "None"),
    ];
    for (input, expected) in cases {
        let expr = crate::neuro_agent_ir_parse::parse_expr_text(input)
            .unwrap_or_else(|| IrExpr::Var(String::new()));
        let rendered =
            crate::neuro_agent_ir_codegen::render_expr_for(&expr, true, CodeLanguage::Rust);
        assert_eq!(rendered, expected, "{input}");
    }
}

#[test]
fn renders_rust_slice_buffer_option_and_foreach_statements() {
    let mut ir = FlowIr::empty();
    ir.name = "scan".to_owned();
    ir.params = vec![
        ("data".to_owned(), "&[u8]".to_owned()),
        ("out".to_owned(), "&mut [u32]".to_owned()),
        ("index".to_owned(), "usize".to_owned()),
    ];
    ir.return_type = "Result<u32, i64>".to_owned();
    let stmts = vec![
        IrStmt::Guard {
            cond: IrExpr::Binary(
                "==".to_owned(),
                Box::new(IrExpr::Index(
                    Box::new(IrExpr::Var("data".to_owned())),
                    Box::new(IrExpr::Var("index".to_owned())),
                )),
                Box::new(IrExpr::Int(0)),
            ),
            ret: IrExpr::Var("None".to_owned()),
        },
        IrStmt::Let {
            name: "byte".to_owned(),
            ty: "i64".to_owned(),
            expr: IrExpr::Cast(
                Box::new(IrExpr::Index(
                    Box::new(IrExpr::Var("data".to_owned())),
                    Box::new(IrExpr::Var("index".to_owned())),
                )),
                "u32".to_owned(),
            ),
        },
        IrStmt::IndexAssign {
            name: "out".to_owned(),
            index: IrExpr::Var("index".to_owned()),
            expr: IrExpr::Call("Some".to_owned(), vec![IrExpr::Var("byte".to_owned())]),
        },
        IrStmt::ForEach {
            var: "item".to_owned(),
            iter: IrExpr::Var("data".to_owned()),
            body: vec![IrStmt::Expr(IrExpr::Method(
                Box::new(IrExpr::Var("out".to_owned())),
                "push".to_owned(),
                vec![IrExpr::Unary(
                    "*".to_owned(),
                    Box::new(IrExpr::Var("item".to_owned())),
                )],
            ))],
        },
        IrStmt::Return(IrExpr::Call(
            "Ok".to_owned(),
            vec![IrExpr::Var("byte".to_owned())],
        )),
    ];
    ir.blocks = vec![FlowBlock {
        label: "entry".to_owned(),
        stmts,
        successors: Vec::new(),
    }];
    let renderer = crate::neuro_agent_ir_codegen::Renderer {
        language: CodeLanguage::Rust,
        ty: "i64".to_owned(),
        magic: BTreeMap::new(),
        globals: BTreeSet::new(),
    };
    let mut lines = Vec::new();
    renderer.render(&ir, &mut lines);
    let source = lines.join("\n");
    for needle in [
        "if data[index] == 0 {",
        "return None;",
        "let byte: i64 = data[index] as u32;",
        "out[index] = Some(byte);",
        "for item in data {",
        "out.push(*item);",
        "Ok(byte)",
    ] {
        assert!(source.contains(needle), "missing `{needle}` in:\n{source}");
    }
}
