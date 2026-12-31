use crate::neuro_agent_ir::{FlowBlock, FlowIr, IrExpr, IrLoop, IrStmt, dataflow_edges};
use crate::neuro_agent_ir_rules::{parse_rules, ParsedRules};
use crate::neuro_agent_ir_validate::validate_rules;
use crate::neuro_agent_plan::TaskIntent;

fn explicit_blocks(rules: &ParsedRules) -> Vec<FlowBlock> {
    let mut blocks = Vec::new();
    let lets: Vec<IrStmt> = rules
        .lets
        .iter()
        .map(|(name, expr)| IrStmt::Let {
            name: name.clone(),
            ty: String::new(),
            expr: expr.clone(),
        })
        .collect();
    if rules.guards.is_empty() {
        let mut stmts = lets;
        if let Some(ret) = rules.fallback.clone() {
            stmts.push(IrStmt::Return(ret));
        }
        blocks.push(FlowBlock {
            label: "entry".to_owned(),
            stmts,
            successors: Vec::new(),
        });
        return blocks;
    }
    let first = if rules.guards.len() > 1 {
        "check_0".to_owned()
    } else {
        "fallback".to_owned()
    };
    blocks.push(FlowBlock {
        label: "entry".to_owned(),
        stmts: lets,
        successors: vec![first],
    });
    for (index, (cond, ret)) in rules.guards.iter().enumerate() {
        let next = if index + 1 < rules.guards.len() {
            format!("check_{}", index + 1)
        } else {
            "fallback".to_owned()
        };
        blocks.push(FlowBlock {
            label: format!("check_{index}"),
            stmts: vec![IrStmt::Guard {
                cond: cond.clone(),
                ret: ret.clone(),
            }],
            successors: vec![next],
        });
    }
    if let Some(ret) = rules.fallback.clone() {
        blocks.push(FlowBlock {
            label: "fallback".to_owned(),
            stmts: vec![IrStmt::Return(ret)],
            successors: Vec::new(),
        });
    }
    blocks
}

fn synth_array(ir: &mut FlowIr, params: &[(String, String)], loop_bound: &str) {
    let array = params
        .iter()
        .find(|(_, ty)| {
            let trimmed = ty.trim();
            trimmed.starts_with('[') || trimmed.starts_with("&[") || trimmed.starts_with("Vec<")
        })
        .cloned();
    let Some((param, _ty)) = array else {
        return;
    };
    let extras: Vec<IrExpr> = params
        .iter()
        .filter(|(name, ty)| {
            *name != param
                && !ty.trim().starts_with('[')
                && !ty.trim().starts_with("&[")
                && !ty.trim().starts_with("Vec<")
        })
        .map(|(name, _)| IrExpr::Var(name.clone()))
        .collect();
    let bound = (!loop_bound.trim().is_empty()).then(|| loop_bound.to_owned());
    ir.blocks = vec![FlowBlock {
        label: "entry".to_owned(),
        stmts: vec![
            IrStmt::Loop(IrLoop::Array {
                index: "index".to_owned(),
                param,
                acc: "total".to_owned(),
                ty: "i64".to_owned(),
                extra: extras,
                bound,
            }),
            IrStmt::Return(IrExpr::Var("total".to_owned())),
        ],
        successors: Vec::new(),
    }];
    ir.looped = true;
}

fn synth_progression(ir: &mut FlowIr, params: &[(String, String)]) {
    let Some((param, _)) = params.first() else {
        return;
    };
    let total = IrExpr::Var("total".to_owned());
    let item = IrExpr::Binary(
        "+".to_owned(),
        Box::new(IrExpr::Var("index".to_owned())),
        Box::new(IrExpr::Int(1)),
    );
    ir.blocks = vec![FlowBlock {
        label: "entry".to_owned(),
        stmts: vec![
            IrStmt::Guard {
                cond: IrExpr::Binary(
                    "<=".to_owned(),
                    Box::new(IrExpr::Var(param.clone())),
                    Box::new(IrExpr::Int(0)),
                ),
                ret: IrExpr::Int(0),
            },
            IrStmt::Loop(IrLoop::Range {
                var: "index".to_owned(),
                from: IrExpr::Int(0),
                to: IrExpr::Var(param.clone()),
                acc: "total".to_owned(),
                ty: "i64".to_owned(),
                item,
            }),
            IrStmt::Return(total),
        ],
        successors: Vec::new(),
    }];
    ir.looped = true;
}

pub fn build_ir(
    name: &str,
    params: &[(String, String)],
    return_type: &str,
    description: &str,
    vault_context: &str,
    intent: TaskIntent,
    loop_bound: &str,
) -> FlowIr {
    let mut ir = FlowIr::empty();
    name.clone_into(&mut ir.name);
    ir.params = params.to_vec();
    return_type.clone_into(&mut ir.return_type);
    let mut rules = parse_rules(description);
    if !rules.has_explicit() {
        rules = crate::neuro_agent_ir_synth::synth_rules(description, params);
    }
    if rules.has_explicit() && validate_rules(&mut rules, params, vault_context) {
        let complete = rules.fallback.is_some()
            || return_type.trim().is_empty()
            || return_type.trim() == "()"
            || return_type.trim() == "void";
        if complete && rules.has_explicit() {
            let count = rules.lets.len()
                + rules.guards.len()
                + usize::from(rules.fallback.is_some());
            ir.blocks = explicit_blocks(&rules);
            ir.explicit_rules = count.max(1);
            ir.dataflow = dataflow_edges(&ir.consts, &ir.blocks);
            return ir;
        }
    }
    if intent == TaskIntent::SumLoop {
        let has_array = params.iter().any(|(_, ty)| {
            let trimmed = ty.trim();
            trimmed.starts_with('[') || trimmed.starts_with("&[") || trimmed.starts_with("Vec<")
        });
        if has_array {
            synth_array(&mut ir, params, loop_bound);
        } else if params.len() == 1 {
            synth_progression(&mut ir, params);
        }
        ir.dataflow = dataflow_edges(&ir.consts, &ir.blocks);
    }
    ir
}

pub fn conditions_for(ir: &FlowIr) -> Vec<String> {
    let mut out = Vec::new();
    for block in &ir.blocks {
        for stmt in &block.stmts {
            match stmt {
                IrStmt::Guard { cond, .. } => {
                    let text = format!("if {}", crate::neuro_agent_ir_codegen::render_expr(cond, true));
                    if !out.iter().any(|item| item == &text) {
                        out.push(text);
                    }
                }
                IrStmt::Loop(IrLoop::Range { var, from, to, .. }) => {
                    let text = format!(
                        "for {var} in {}..{}",
                        crate::neuro_agent_ir_codegen::render_expr(from, true),
                        crate::neuro_agent_ir_codegen::render_expr(to, true)
                    );
                    if !out.iter().any(|item| item == &text) {
                        out.push(text);
                    }
                }
                IrStmt::Loop(IrLoop::Array { index, bound, .. }) => {
                    let bound = bound.as_deref().unwrap_or("4");
                    out.push(format!("for {index} in 0..{bound}"));
                }
                IrStmt::Let { .. } | IrStmt::Return(_) => {}
            }
        }
    }
    out
}

pub fn constant_used(ir: &FlowIr, name: &str) -> bool {
    ir.blocks.iter().any(|block| {
        block.stmts.iter().any(|stmt| {
            let mut reads = stmt.reads();
            reads.sort();
            reads.iter().any(|item| item == name)
        })
    })
}
