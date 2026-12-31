use crate::neuro_agent_ir::{FlowIr, IrExpr, IrLoop, IrStmt};
use crate::verify_pool_types::CodeLanguage;
use std::collections::{BTreeMap, BTreeSet};

const ALLOWED_MAGIC: [u64; 8] = [0, 1, 2, 4, 8, 16, 32, 64];

fn is_allowed_magic(value: i64) -> bool {
    ALLOWED_MAGIC.contains(&value.unsigned_abs())
}

fn magic_name(value: i64) -> String {
    format!("GUARD_VALUE_{}", value.to_string().replace('-', "N"))
}

pub fn render_expr_magic_ctx(
    expr: &IrExpr,
    top: bool,
    magic: &BTreeMap<i64, String>,
    language: CodeLanguage,
    globals: &BTreeSet<String>,
) -> String {
    match expr {
        IrExpr::Int(value) => magic
            .get(value)
            .cloned()
            .unwrap_or_else(|| value.to_string()),
        IrExpr::Bool(value) => value.to_string(),
        IrExpr::Var(name) => {
            if language == CodeLanguage::Rust && globals.contains(name) {
                format!("__bpc_{name}_load()")
            } else {
                name.clone()
            }
        }
        IrExpr::Unary(op, inner) => format!(
            "{op}{}",
            render_expr_magic_ctx(inner, false, magic, language, globals)
        ),
        IrExpr::Binary(op, left, right) => {
            let text = format!(
                "{} {op} {}",
                render_expr_magic_ctx(left, false, magic, language, globals),
                render_expr_magic_ctx(right, false, magic, language, globals)
            );
            if top {
                text
            } else {
                format!("({text})")
            }
        }
        IrExpr::Call(name, args) => {
            let parts: Vec<String> = args
                .iter()
                .map(|arg| render_expr_magic_ctx(arg, true, magic, language, globals))
                .collect();
            format!("{name}({})", parts.join(", "))
        }
        IrExpr::Field(base, field) => format!(
            "{}.{field}",
            render_expr_magic_ctx(base, false, magic, language, globals)
        ),
        IrExpr::Index(base, index) => format!(
            "{}[{}]",
            render_expr_magic_ctx(base, false, magic, language, globals),
            render_expr_magic_ctx(index, true, magic, language, globals)
        ),
        IrExpr::Method(base, name, args) => {
            let base_text = render_expr_magic_ctx(base, false, magic, language, globals);
            let parts: Vec<String> = args
                .iter()
                .map(|arg| render_expr_magic_ctx(arg, true, magic, language, globals))
                .collect();
            format!("{base_text}.{name}({})", parts.join(", "))
        }
        IrExpr::Cast(inner, ty) => format!(
            "{} as {ty}",
            render_expr_magic_ctx(inner, false, magic, language, globals)
        ),
        IrExpr::Cond(cond, then_expr, else_expr) => {
            let cond_text = render_expr_magic_ctx(cond, true, magic, language, globals);
            let then_text = render_expr_magic_ctx(then_expr, true, magic, language, globals);
            let else_text = render_expr_magic_ctx(else_expr, true, magic, language, globals);
            match language {
                CodeLanguage::BPlus => {
                    format!("when {{ {cond_text} => {then_text}, _ => {else_text} }}")
                }
                CodeLanguage::Rust => {
                    format!("(if {cond_text} {{ {then_text} }} else {{ {else_text} }})")
                }
            }
        }
    }
}

fn collect_magic_expr(expr: &IrExpr, magic: &mut BTreeMap<i64, String>) {
    match expr {
        IrExpr::Int(value) => {
            if !is_allowed_magic(*value) {
                magic.insert(*value, magic_name(*value));
            }
        }
        IrExpr::Bool(_) | IrExpr::Var(_) => {}
        IrExpr::Unary(_, inner) | IrExpr::Field(inner, _) | IrExpr::Cast(inner, _) => {
            collect_magic_expr(inner, magic);
        }
        IrExpr::Index(base, index) => {
            collect_magic_expr(base, magic);
            collect_magic_expr(index, magic);
        }
        IrExpr::Method(base, _, args) => {
            collect_magic_expr(base, magic);
            for arg in args {
                collect_magic_expr(arg, magic);
            }
        }
        IrExpr::Binary(_, left, right) => {
            collect_magic_expr(left, magic);
            collect_magic_expr(right, magic);
        }
        IrExpr::Call(_, args) => {
            for arg in args {
                collect_magic_expr(arg, magic);
            }
        }
        IrExpr::Cond(cond, then_expr, else_expr) => {
            collect_magic_expr(cond, magic);
            collect_magic_expr(then_expr, magic);
            collect_magic_expr(else_expr, magic);
        }
    }
}

fn collect_magic_stmt(stmt: &IrStmt, magic: &mut BTreeMap<i64, String>) {
    match stmt {
        IrStmt::Let { expr, .. }
        | IrStmt::Var { expr, .. }
        | IrStmt::Assign { expr, .. }
        | IrStmt::Return(expr)
        | IrStmt::Expr(expr) => collect_magic_expr(expr, magic),
        IrStmt::Guard { cond, ret } => {
            collect_magic_expr(cond, magic);
            collect_magic_expr(ret, magic);
        }
        IrStmt::If { cond, body } | IrStmt::While { cond, body } => {
            collect_magic_expr(cond, magic);
            for item in body {
                collect_magic_stmt(item, magic);
            }
        }
        IrStmt::Loop(IrLoop::Range { from, to, item, .. }) => {
            collect_magic_expr(from, magic);
            collect_magic_expr(to, magic);
            collect_magic_expr(item, magic);
        }
        IrStmt::Loop(IrLoop::Array { extra, .. }) => {
            for item in extra {
                collect_magic_expr(item, magic);
            }
        }
        IrStmt::Loop(IrLoop::Fold(spec) | IrLoop::Scan(spec)) => {
            for expr in crate::neuro_agent_ir_codegen_collection::collection_exprs(spec) {
                collect_magic_expr(expr, magic);
            }
        }
        IrStmt::WhileLen { body, .. } => {
            for item in body {
                collect_magic_stmt(item, magic);
            }
        }
        IrStmt::ForEach { iter, body, .. } => {
            collect_magic_expr(iter, magic);
            for item in body {
                collect_magic_stmt(item, magic);
            }
        }
        IrStmt::IndexAssign { index, expr, .. } => {
            collect_magic_expr(index, magic);
            collect_magic_expr(expr, magic);
        }
    }
}

pub fn collect_magic(ir: &FlowIr, magic: &mut BTreeMap<i64, String>) {
    for block in &ir.blocks {
        for stmt in &block.stmts {
            collect_magic_stmt(stmt, magic);
        }
    }
    for helper in &ir.helpers {
        for stmt in &helper.stmts {
            collect_magic_stmt(stmt, magic);
        }
    }
}

pub fn magic_lines(
    magic: &BTreeMap<i64, String>,
    language: CodeLanguage,
    ty: &str,
) -> Vec<String> {
    let rust_ty = if ty.trim().is_empty() { "i64" } else { ty.trim() };
    magic
        .iter()
        .map(|(value, name)| match language {
            CodeLanguage::BPlus => format!("const {name}: i64 = {value}"),
            CodeLanguage::Rust => format!("const {name}: {rust_ty} = {value};"),
        })
        .collect()
}
