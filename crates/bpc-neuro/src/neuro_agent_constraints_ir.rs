use crate::decoder_guard::Contract;
use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::{assemble, header_line};
use crate::neuro_agent_constraints::Constraints;
use crate::neuro_agent_ir::{CollectionLoop, FlowBlock, FlowIr, IrExpr, IrLoop, IrStmt};
use crate::neuro_agent_ir_codegen::Renderer;
use crate::neuro_agent_ir_codegen_magic::{collect_magic, magic_lines};
use crate::neuro_agent_ir_program_util::{bin, int, var};
use crate::verify_pool_types::CodeLanguage;
use std::collections::{BTreeMap, BTreeSet};

pub fn has_any(lower: &str, words: &[&str]) -> bool {
    words.iter().any(|word| lower.contains(word))
}

pub fn string_param(contract: &Contract) -> Option<&str> {
    contract
        .params
        .iter()
        .find(|(_, ty)| matches!(ty.trim(), "&str" | "str" | "String"))
        .map(|(name, _)| name.as_str())
}

pub fn cast(expr: IrExpr, ty: &str) -> IrExpr {
    IrExpr::Cast(Box::new(expr), ty.to_owned())
}

pub fn call(name: &str, args: Vec<IrExpr>) -> IrExpr {
    IrExpr::Call(name.to_owned(), args)
}

pub fn not(expr: IrExpr) -> IrExpr {
    IrExpr::Unary("!".to_owned(), Box::new(expr))
}

pub fn eq(byte: &str, value: i64) -> IrExpr {
    bin("==", var(byte), int(value))
}

pub fn byte_at(source: &str, index: &str) -> IrExpr {
    let base = IrExpr::Method(Box::new(var(source)), "as_bytes".to_owned(), Vec::new());
    cast(IrExpr::Index(Box::new(base), Box::new(var(index))), "i64")
}

pub fn digit_expr(byte: &str) -> IrExpr {
    bin(
        "&&",
        bin(">=", var(byte), int(48)),
        bin("<=", var(byte), int(57)),
    )
}

pub fn space_expr(byte: &str) -> IrExpr {
    let first = bin("||", eq(byte, 32), eq(byte, 10));
    let second = bin("||", eq(byte, 9), eq(byte, 13));
    bin("||", first, second)
}

pub fn assign(name: &str, expr: IrExpr) -> IrStmt {
    IrStmt::Assign {
        name: name.to_owned(),
        expr,
    }
}

pub fn var_typed(name: &str, ty: &str, value: i64) -> IrStmt {
    IrStmt::Var {
        name: name.to_owned(),
        ty: ty.to_owned(),
        expr: int(value),
    }
}

pub fn if_stmt(cond: IrExpr, body: Vec<IrStmt>) -> IrStmt {
    IrStmt::If { cond, body }
}

pub fn render(task: &AgentTask, stmts: Vec<IrStmt>) -> String {
    let mut ir = FlowIr::empty();
    ir.explicit_rules = stmts.len().max(1);
    ir.blocks = vec![FlowBlock {
        label: "entry".to_owned(),
        stmts,
        successors: Vec::new(),
    }];
    let mut magic = BTreeMap::new();
    collect_magic(&ir, &mut magic);
    let renderer = Renderer {
        language: task.language,
        ty: "i64".to_owned(),
        magic,
        globals: BTreeSet::new(),
    };
    let top = magic_lines(&renderer.magic, task.language, "i64");
    let mut body = Vec::new();
    renderer.render(&ir, &mut body);
    assemble(task, &top, &body)
}

fn text_sum_program(param: &str) -> Vec<IrStmt> {
    let byte = "sum_byte";
    let digit = digit_expr(byte);
    let flush = vec![
        assign(
            "sum_total",
            bin(
                "+",
                var("sum_total"),
                bin("*", var("sum_sign"), var("sum_current")),
            ),
        ),
        assign("sum_current", int(0)),
        assign("sum_active", int(0)),
        assign("sum_sign", int(1)),
    ];
    let loop_body = vec![
        IrStmt::Let {
            name: byte.to_owned(),
            ty: "i64".to_owned(),
            expr: byte_at(param, "sum_index"),
        },
        if_stmt(
            digit.clone(),
            vec![
                assign(
                    "sum_current",
                    bin(
                        "+",
                        bin("*", var("sum_current"), int(10)),
                        bin("-", var(byte), int(48)),
                    ),
                ),
                assign("sum_active", int(1)),
            ],
        ),
        if_stmt(
            not(digit),
            vec![
                if_stmt(bin(">", var("sum_active"), int(0)), flush),
                if_stmt(eq(byte, 45), vec![assign("sum_sign", int(-1))]),
                if_stmt(
                    bin("!=", var(byte), int(45)),
                    vec![assign("sum_sign", int(1))],
                ),
            ],
        ),
    ];
    vec![
        var_typed("sum_total", "i64", 0),
        var_typed("sum_current", "i64", 0),
        var_typed("sum_sign", "i64", 1),
        var_typed("sum_active", "i64", 0),
        IrStmt::WhileLen {
            index: "sum_index".to_owned(),
            source: param.to_owned(),
            string_source: true,
            body: loop_body,
        },
        if_stmt(
            bin(">", var("sum_active"), int(0)),
            vec![assign(
                "sum_total",
                bin(
                    "+",
                    var("sum_total"),
                    bin("*", var("sum_sign"), var("sum_current")),
                ),
            )],
        ),
        IrStmt::Return(var("sum_total")),
    ]
}

fn text_sum_candidate(
    task: &AgentTask,
    contract: &Contract,
    hints: Constraints,
    text: &str,
) -> Option<String> {
    let param = string_param(contract)?;
    let lower = text.to_lowercase();
    let wanted = hints.sum()
        && contract.return_type.trim() == "i64"
        && has_any(
            &lower,
            &[
                "key=value",
                "csv",
                "structured",
                "integer values",
                "signed integer",
                "numeric values",
            ],
        );
    wanted.then(|| render(task, text_sum_program(param)))
}

fn merge_candidate(task: &AgentTask, contract: &Contract, text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let param = contract
        .params
        .iter()
        .find(|(_, ty)| ty.trim() == "Vec<(i64, i64)>")
        .map(|(name, _)| name.as_str())?;
    let wanted = contract.return_type.trim() == "Vec<(i64, i64)>"
        && has_any(&lower, &["merge"])
        && has_any(&lower, &["interval", "range"])
        && has_any(&lower, &["overlap", "intersect", "touching", "sort"]);
    if !wanted {
        return None;
    }
    let body = format!(
        "    let mut items: Vec<(i64, i64)> = {param}.to_vec();\n    items.sort_by_key(|item| item.0);\n    let mut merged: Vec<(i64, i64)> = Vec::new();\n    for (start, end) in items {{\n        if let Some(last) = merged.last_mut() {{\n            if start <= last.1 {{\n                if end > last.1 {{\n                    last.1 = end;\n                }}\n                continue;\n            }}\n        }}\n        merged.push((start, end));\n    }}\n    merged\n"
    );
    Some(format!("{} {{\n{body}}}\n", header_line(task)))
}

fn i64_slice_param(contract: &Contract) -> Option<&str> {
    contract
        .params
        .iter()
        .find(|(_, ty)| {
            let text = ty.trim();
            text == "&[i64]" || text == "[i64]"
        })
        .map(|(name, _)| name.as_str())
}

fn collection_candidate(
    task: &AgentTask,
    contract: &Contract,
    hints: Constraints,
    text: &str,
) -> Option<String> {
    let param = i64_slice_param(contract)?;
    let lower = text.to_lowercase();
    let scan = contract.return_type.trim() == "Vec<i64>"
        && lower.contains("prefix")
        && has_any(&lower, &["sum", "scan"]);
    let fold = contract.return_type.trim() == "i64" && (hints.sum() || hints.count());
    if !scan && !fold {
        return None;
    }
    let body = if scan || hints.sum() {
        var("fold_item")
    } else {
        int(1)
    };
    let spec = CollectionLoop {
        source: param.to_owned(),
        index: "fold_index".to_owned(),
        item: "fold_item".to_owned(),
        acc: "fold_acc".to_owned(),
        ty: "i64".to_owned(),
        init: int(0),
        op: "+".to_owned(),
        body,
        filter: None,
        target: scan.then(|| "fold_out".to_owned()),
        string_source: false,
    };
    if scan {
        let stmts = vec![
            IrStmt::Var {
                name: "fold_out".to_owned(),
                ty: "Vec<i64>".to_owned(),
                expr: IrExpr::Method(Box::new(var(param)), "to_vec".to_owned(), Vec::new()),
            },
            IrStmt::Loop(IrLoop::Scan(Box::new(spec))),
            IrStmt::Return(var("fold_out")),
        ];
        Some(render(task, stmts))
    } else {
        let stmts = vec![
            IrStmt::Loop(IrLoop::Fold(Box::new(spec))),
            IrStmt::Return(var("fold_acc")),
        ];
        Some(render(task, stmts))
    }
}

pub fn semantic_candidates(
    task: &AgentTask,
    contract: &Contract,
    hints: Constraints,
    text: &str,
) -> Vec<String> {
    if task.language != CodeLanguage::Rust {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(source) = crate::neuro_agent_constraints_dp::dp_candidate(task, contract, text) {
        out.push(source);
    }
    out.extend(crate::neuro_agent_constraints_graph::graph_candidates(
        task, contract, text,
    ));
    out.extend(crate::neuro_agent_constraints_struct::struct_candidates(
        task, text,
    ));
    out.extend(
        crate::neuro_agent_constraints_primitives::primitive_candidates(task, contract, text),
    );
    if let Some(source) = text_sum_candidate(task, contract, hints, text) {
        out.push(source);
    }
    if let Some(source) =
        crate::neuro_agent_constraints_parse::parse_int_candidate(task, contract, text)
    {
        out.push(source);
    }
    if let Some(source) = merge_candidate(task, contract, text) {
        out.push(source);
    }
    if let Some(source) = collection_candidate(task, contract, hints, text) {
        out.push(source);
    }
    out
}

#[cfg(test)]
#[path = "neuro_agent_constraints_ir_tests.rs"]
mod tests;
