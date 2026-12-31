use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::{
    assemble, constant_parts, numeric_type, default_literal,
};
use crate::neuro_agent_ir::{FlowIr, IrExpr, IrLoop, IrStmt};
use crate::neuro_agent_plan::TaskPlan;
use crate::verify_pool_types::CodeLanguage;

fn eq_terms(expr: &IrExpr, out: &mut Vec<String>) -> bool {
    match expr {
        IrExpr::Binary(op, left, right) if op == "&&" => {
            eq_terms(left, out) && eq_terms(right, out)
        }
        IrExpr::Binary(op, left, right) if op == "==" => {
            out.push(format!(
                "({} ^ {})",
                render_expr(left, false),
                render_expr(right, false)
            ));
            true
        }
        _ => false,
    }
}

fn render_cond(expr: &IrExpr) -> String {
    let mut terms = Vec::new();
    if eq_terms(expr, &mut terms) && terms.len() >= 2 {
        return format!("({}) == 0", terms.join(" | "));
    }
    render_expr(expr, true)
}

pub fn render_expr(expr: &IrExpr, top: bool) -> String {
    match expr {
        IrExpr::Int(value) => value.to_string(),
        IrExpr::Bool(value) => value.to_string(),
        IrExpr::Var(name) => name.clone(),
        IrExpr::Unary(op, inner) => format!("{op}{}", render_expr(inner, false)),
        IrExpr::Binary(op, left, right) => {
            let text = format!(
                "{} {op} {}",
                render_expr(left, false),
                render_expr(right, false)
            );
            if top {
                text
            } else {
                format!("({text})")
            }
        }
        IrExpr::Call(name, args) => {
            let parts: Vec<String> = args.iter().map(|arg| render_expr(arg, true)).collect();
            format!("{name}({})", parts.join(", "))
        }
        IrExpr::Field(base, field) => {
            format!("{}.{field}", render_expr(base, false))
        }
    }
}

fn const_lines(plan: &TaskPlan, language: CodeLanguage) -> Vec<String> {
    let ty = numeric_type(plan);
    constant_parts(plan)
        .into_iter()
        .map(|(name, value)| {
            let item_ty = if name.starts_with("LENGTH") {
                "usize".to_owned()
            } else {
                ty.clone()
            };
            match language {
                CodeLanguage::BPlus => format!("const {name}: {item_ty} = {value}"),
                CodeLanguage::Rust => format!("const {name}: {item_ty} = {value};"),
            }
        })
        .collect()
}

struct Renderer {
    language: CodeLanguage,
    ty: String,
}

impl Renderer {
    fn semicolon(&self) -> &'static str {
        match self.language {
            CodeLanguage::BPlus => "",
            CodeLanguage::Rust => ";",
        }
    }

    fn array_bound(&self, bound: Option<&str>, param: &str) -> String {
        if let Some(value) = bound.filter(|item| !item.trim().is_empty()) {
            if self.language == CodeLanguage::Rust {
                if value.trim().starts_with("len(") {
                    return format!("{param}.len()");
                }
                return value.trim().to_owned();
            }
            return value.trim().to_owned();
        }
        match self.language {
            CodeLanguage::Rust => format!("{param}.len()"),
            CodeLanguage::BPlus => format!("len({param})"),
        }
    }

    fn item_expr(base: String, extra: &[IrExpr]) -> String {
        let mut parts = vec![base];
        for item in extra {
            parts.push(render_expr(item, true));
        }
        parts.join(" + ")
    }

    fn render_loop(&self, loop_node: &IrLoop, out: &mut Vec<String>) {
        match loop_node {
            IrLoop::Range {
                var,
                from,
                to,
                acc,
                ty,
                item,
            } => {
                let init_ty = if ty.trim().is_empty() {
                    self.ty.clone()
                } else {
                    ty.clone()
                };
                let init_prefix = match self.language {
                    CodeLanguage::BPlus => format!("var {acc}: {init_ty} = 0"),
                    CodeLanguage::Rust => format!("let mut {acc}: {init_ty} = 0;"),
                };
                out.push(init_prefix);
                let header = format!(
                    "for {var} in {}..{} {{",
                    render_expr(from, true),
                    render_expr(to, true)
                );
                out.push(header);
                let body = Self::item_expr(render_expr(item, true), &[]);
                out.push(format!(
                    "    {acc} += {body}{}",
                    self.semicolon()
                ));
                out.push("}".to_owned());
            }
            IrLoop::Array {
                index,
                param,
                acc,
                ty,
                extra,
                bound,
            } => {
                let init_ty = if ty.trim().is_empty() {
                    self.ty.clone()
                } else {
                    ty.clone()
                };
                let init_prefix = match self.language {
                    CodeLanguage::BPlus => format!("var {acc}: {init_ty} = 0"),
                    CodeLanguage::Rust => format!("let mut {acc}: {init_ty} = 0;"),
                };
                out.push(init_prefix);
                let bound_text = self.array_bound(bound.as_deref(), param);
                out.push(format!("for {index} in 0..{bound_text} {{"));
                let base = format!("{param}[{index}]");
                let item = Self::item_expr(base, extra);
                out.push(format!(
                    "    {acc} += {item}{}",
                    self.semicolon()
                ));
                out.push("}".to_owned());
            }
        }
    }

    fn render_stmt(&self, stmt: &IrStmt, tail: bool, out: &mut Vec<String>) {
        let semi = self.semicolon();
        match stmt {
            IrStmt::Let { name, ty, expr } => {
                let ty_text = if ty.trim().is_empty() {
                    self.ty.clone()
                } else {
                    ty.clone()
                };
                out.push(format!(
                    "let {name}: {ty_text} = {}{semi}",
                    render_expr(expr, true)
                ));
            }
            IrStmt::Guard { cond, ret } => {
                out.push(format!("if {} {{", render_cond(cond)));
                out.push(format!(
                    "    return {}{semi}",
                    render_expr(ret, true)
                ));
                out.push("}".to_owned());
            }
            IrStmt::Loop(loop_node) => self.render_loop(loop_node, out),
            IrStmt::Return(expr) => {
                if self.language == CodeLanguage::Rust && tail {
                    out.push(render_expr(expr, true));
                } else {
                    out.push(format!("return {}{semi}", render_expr(expr, true)));
                }
            }
        }
    }

    fn render(&self, ir: &FlowIr, out: &mut Vec<String>) {
        let last_block = ir.blocks.len().saturating_sub(1);
        for (block_index, block) in ir.blocks.iter().enumerate() {
            let last_stmt = block.stmts.len().saturating_sub(1);
            for (stmt_index, stmt) in block.stmts.iter().enumerate() {
                let tail = block_index == last_block && stmt_index == last_stmt;
                self.render_stmt(stmt, tail, out);
            }
        }
    }
}

pub fn ir_candidates(task: &AgentTask, plan: &TaskPlan) -> Vec<String> {
    let ir = &plan.ir;
    if !ir.has_program() {
        return Vec::new();
    }
    let mut body = Vec::new();
    let renderer = Renderer {
        language: task.language,
        ty: numeric_type(plan),
    };
    renderer.render(ir, &mut body);
    if body.is_empty() && plan.has_return() {
        body.push(default_literal(&plan.return_type));
    }
    let consts = const_lines(plan, task.language);
    vec![assemble(task, &consts, &body)]
}
