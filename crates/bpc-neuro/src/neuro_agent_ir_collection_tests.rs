use crate::neuro_agent::AgentTask;
use crate::neuro_agent_ir::{CollectionLoop, IrExpr, IrLoop, IrStmt};
use crate::neuro_agent_ir_codegen::Renderer;
use crate::neuro_agent_ir_program_util::{int, var};
use crate::verify_pool_types::CodeLanguage;
use std::collections::{BTreeMap, BTreeSet};

fn collection(
    source: &str,
    item: &str,
    acc: &str,
    op: &str,
    body: &str,
    string_source: bool,
) -> CollectionLoop {
    CollectionLoop {
        source: source.to_owned(),
        index: "index".to_owned(),
        item: item.to_owned(),
        acc: acc.to_owned(),
        ty: "i64".to_owned(),
        init: int(0),
        op: op.to_owned(),
        body: var(body),
        filter: None,
        target: None,
        string_source,
    }
}

fn fold_stmt(spec: CollectionLoop) -> IrStmt {
    IrStmt::Loop(IrLoop::Fold(Box::new(spec)))
}

fn scan_stmt(spec: CollectionLoop) -> IrStmt {
    IrStmt::Loop(IrLoop::Scan(Box::new(spec)))
}

fn render_body(language: CodeLanguage, stmts: Vec<IrStmt>) -> String {
    let renderer = Renderer {
        language,
        ty: "i64".to_owned(),
        magic: BTreeMap::new(),
        globals: BTreeSet::new(),
    };
    let mut ir = crate::neuro_agent_ir::FlowIr::empty();
    ir.blocks.push(crate::neuro_agent_ir::FlowBlock {
        label: "entry".to_owned(),
        stmts,
        successors: Vec::new(),
    });
    let mut lines = Vec::new();
    renderer.render(&ir, &mut lines);
    lines.join("\n")
}

#[test]
fn renders_and_verifies_rust_fold_scan_and_while_len() {
    let fold_body = render_body(
        CodeLanguage::Rust,
        vec![
            fold_stmt(collection("data", "item", "total", "+", "item", false)),
            IrStmt::Return(var("total")),
        ],
    );
    let fold_source = format!(
        "pub fn sum_bytes(data: &[u8]) -> i64 {{\n{fold_body}\n}}\n"
    );
    let fold_task = AgentTask::new(
        CodeLanguage::Rust,
        "src/phase2/sum_bytes.rs",
        "pub fn sum_bytes(data: &[u8]) -> i64",
    )
    .with_test(
        "#[test]\nfn checks_sum_bytes() {\n    assert_eq!(sum_bytes(&[1, 2, 3]), 6);\n    assert_eq!(sum_bytes(&[]), 0);\n}\n",
    );
    let diags = crate::verify_rust_oracle::verify_rust_oracle(&fold_task, &fold_source);
    assert!(diags.is_empty(), "{diags:?}\n{fold_source}");
    let mut scan_spec = collection("data", "item", "total", "+", "item", false);
    scan_spec.target = Some("out".to_owned());
    let scan_body = render_body(CodeLanguage::Rust, vec![scan_stmt(scan_spec)]);
    let scan_source = format!(
        "pub fn prefix_sums(data: &[u8], out: &mut [i64]) {{\n{scan_body}\n}}\n"
    );
    let scan_task = AgentTask::new(
        CodeLanguage::Rust,
        "src/phase2/prefix_sums.rs",
        "pub fn prefix_sums(data: &[u8], out: &mut [i64])",
    )
    .with_test(
        "#[test]\nfn checks_prefix_sums() {\n    let mut out = [0_i64; 3];\n    prefix_sums(&[1, 2, 3], &mut out);\n    assert_eq!(out, [1, 3, 6]);\n}\n",
    );
    let diags = crate::verify_rust_oracle::verify_rust_oracle(&scan_task, &scan_source);
    assert!(diags.is_empty(), "{diags:?}\n{scan_source}");
    let while_body = render_body(
        CodeLanguage::Rust,
        vec![IrStmt::WhileLen {
            index: "index".to_owned(),
            source: "data".to_owned(),
            string_source: false,
            body: vec![IrStmt::IndexAssign {
                name: "out".to_owned(),
                index: var("index"),
                expr: IrExpr::Index(Box::new(var("data")), Box::new(var("index"))),
            }],
        }],
    );
    let while_source = format!(
        "pub fn copy_all(data: &[i64], out: &mut [i64]) {{\n{while_body}\n}}\n"
    );
    let while_task = AgentTask::new(
        CodeLanguage::Rust,
        "src/phase2/copy_all.rs",
        "pub fn copy_all(data: &[i64], out: &mut [i64])",
    )
    .with_test(
        "#[test]\nfn checks_copy_all() {\n    let mut out = [0_i64; 3];\n    copy_all(&[4, 5, 6], &mut out);\n    assert_eq!(out, [4, 5, 6]);\n}\n",
    );
    let diags = crate::verify_rust_oracle::verify_rust_oracle(&while_task, &while_source);
    assert!(diags.is_empty(), "{diags:?}\n{while_source}");
}

#[test]
fn synthesizes_fold_and_scan_from_prose_through_plan() {
    let fold_task = AgentTask::new(
        CodeLanguage::Rust,
        "src/phase2/sum_spec.rs",
        "pub fn sum_spec(data: &[u8]) -> i64",
    )
    .with_spec("fold data with + from 0 into total")
    .with_test("#[test]\nfn checks_sum_spec() {\n    assert_eq!(sum_spec(&[2, 3, 4]), 9);\n}\n");
    let fold_plan = crate::neuro_agent_plan::plan_task(&fold_task, "");
    let fold_source = crate::neuro_agent_ir_codegen::ir_candidates(&fold_task, &fold_plan)
        .first()
        .cloned()
        .unwrap_or_default();
    assert!(fold_source.contains("while index < (data).len()"), "{fold_source}");
    let diags = crate::verify_rust_oracle::verify_rust_oracle(&fold_task, &fold_source);
    assert!(diags.is_empty(), "{diags:?}\n{fold_source}");
    let scan_task = AgentTask::new(
        CodeLanguage::Rust,
        "src/phase2/prefix_spec.rs",
        "pub fn prefix_spec(data: &[u8], out: &mut [i64]) -> i64",
    )
    .with_spec("scan data into out with + from 0 into total")
    .with_test(
        "#[test]\nfn checks_prefix_spec() {\n    let mut out = [0_i64; 3];\n    assert_eq!(prefix_spec(&[1, 2, 3], &mut out), 6);\n    assert_eq!(out, [1, 3, 6]);\n}\n",
    );
    let scan_plan = crate::neuro_agent_plan::plan_task(&scan_task, "");
    let scan_source = crate::neuro_agent_ir_codegen::ir_candidates(&scan_task, &scan_plan)
        .first()
        .cloned()
        .unwrap_or_default();
    assert!(scan_source.contains("out[index] = total"), "{scan_source}");
    let diags = crate::verify_rust_oracle::verify_rust_oracle(&scan_task, &scan_source);
    assert!(diags.is_empty(), "{diags:?}\n{scan_source}");
}

#[test]
fn renders_string_fold_and_bplus_collection_loop() {
    let rust = render_body(
        CodeLanguage::Rust,
        vec![
            fold_stmt(collection("text", "byte", "total", "+", "byte", true)),
            IrStmt::Return(var("total")),
        ],
    );
    assert!(rust.contains("(text).as_bytes()[index] as i64"), "{rust}");
    assert!(rust.contains("while index < (text).len()"), "{rust}");
    let bplus = render_body(
        CodeLanguage::BPlus,
        vec![
            fold_stmt(collection("values", "value", "total", "+", "value", false)),
            IrStmt::Return(var("total")),
        ],
    );
    assert!(bplus.contains("for index in 0..len(values)"), "{bplus}");
    let source = format!("fn sum_values(values: []i64) -> i64 {{\n{bplus}\n}}\n");
    let diags = crate::verify_bplus::verify_bplus("src/sum_values.bplus", &source);
    assert!(diags.is_empty(), "{diags:?}\n{source}");
}
