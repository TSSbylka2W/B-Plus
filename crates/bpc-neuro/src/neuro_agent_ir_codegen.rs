use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::{assemble, default_literal, numeric_type};
use crate::neuro_agent_ir::{FlowIr, IrExpr, IrFunction, IrStmt};
use crate::neuro_agent_ir_codegen_globals::{const_lines, global_lines};
use crate::neuro_agent_ir_codegen_magic::{collect_magic, magic_lines, render_expr_magic_ctx};
use crate::neuro_agent_plan::TaskPlan;
use crate::verify_pool_types::CodeLanguage;
use std::collections::{BTreeMap, BTreeSet};

pub fn render_expr_for(expr: &IrExpr, top: bool, language: CodeLanguage) -> String {
    render_expr_magic_ctx(expr, top, &BTreeMap::new(), language, &BTreeSet::new())
}

pub struct Renderer {
    pub(crate) language: CodeLanguage,
    pub(crate) ty: String,
    pub(crate) magic: BTreeMap<i64, String>,
    pub(crate) globals: BTreeSet<String>,
}

impl Renderer {
    pub(crate) fn expr(&self, expr: &IrExpr, top: bool) -> String {
        render_expr_magic_ctx(
            expr,
            top,
            &self.magic,
            self.language,
            &self.globals,
        )
    }

    fn semicolon(&self) -> &'static str {
        match self.language {
            CodeLanguage::BPlus => "",
            CodeLanguage::Rust => ";",
        }
    }

    pub(crate) fn render_body(&self, body: &[IrStmt], indent: usize, out: &mut Vec<String>) {
        for stmt in body {
            self.render_stmt(stmt, false, indent, out);
        }
    }

    fn render_return(&self, expr: &IrExpr, tail: bool, pad: &str, out: &mut Vec<String>) {
        if self.language == CodeLanguage::Rust && tail {
            out.push(format!("{pad}{}", self.expr(expr, true)));
        } else {
            out.push(format!(
                "{pad}return {}{}",
                self.expr(expr, true),
                self.semicolon()
            ));
        }
    }

    fn render_stmt(&self, stmt: &IrStmt, tail: bool, indent: usize, out: &mut Vec<String>) {
        let semi = self.semicolon();
        let pad = "    ".repeat(indent);
        match stmt {
            IrStmt::Let { name, ty, expr } => {
                let ty_text = if ty.trim().is_empty() {
                    self.ty.clone()
                } else {
                    ty.clone()
                };
                out.push(format!(
                    "{pad}let {name}: {ty_text} = {}{semi}",
                    self.expr(expr, true)
                ));
            }
            IrStmt::Var { name, ty, expr } => {
                let ty_text = if ty.trim().is_empty() {
                    self.ty.clone()
                } else {
                    ty.clone()
                };
                let keyword = match self.language {
                    CodeLanguage::BPlus => "var",
                    CodeLanguage::Rust => "let mut",
                };
                out.push(format!(
                    "{pad}{keyword} {name}: {ty_text} = {}{semi}",
                    self.expr(expr, true)
                ));
            }
            IrStmt::Assign { name, expr } => {
                if self.language == CodeLanguage::Rust && self.globals.contains(name) {
                    out.push(format!(
                        "{pad}__bpc_{name}_store({});",
                        self.expr(expr, true)
                    ));
                } else {
                    out.push(format!(
                        "{pad}{name} = {}{semi}",
                        self.expr(expr, true)
                    ));
                }
            }
            IrStmt::Guard { cond, ret } => {
                out.push(format!("{pad}if {} {{", self.expr(cond, true)));
                out.push(format!(
                    "{pad}    return {}{semi}",
                    self.expr(ret, true)
                ));
                out.push(format!("{pad}}}"));
            }
            IrStmt::If { cond, body } => {
                out.push(format!("{pad}if {} {{", self.expr(cond, true)));
                self.render_body(body, indent.saturating_add(1), out);
                out.push(format!("{pad}}}"));
            }
            IrStmt::While { cond, body } => {
                out.push(format!("{pad}while {} {{", self.expr(cond, true)));
                self.render_body(body, indent.saturating_add(1), out);
                out.push(format!("{pad}}}"));
            }
            IrStmt::Loop(loop_node) => {
                crate::neuro_agent_ir_codegen_collection::render_loop(loop_node, self, indent, out);
            }
            IrStmt::ForEach { var, iter, body } => {
                out.push(format!("{pad}for {var} in {} {{", self.expr(iter, true)));
                self.render_body(body, indent.saturating_add(1), out);
                out.push(format!("{pad}}}"));
            }
            IrStmt::Expr(expr) => {
                out.push(format!("{pad}{}{semi}", self.expr(expr, true)));
            }
            IrStmt::IndexAssign { name, index, expr } => {
                out.push(format!(
                    "{pad}{name}[{}] = {}{semi}",
                    self.expr(index, true),
                    self.expr(expr, true)
                ));
            }
            IrStmt::WhileLen {
                index,
                source,
                string_source,
                body,
            } => {
                crate::neuro_agent_ir_codegen_collection::render_while_len(
                    index,
                    source,
                    *string_source,
                    body,
                    self,
                    indent,
                    out,
                );
            }
            IrStmt::Return(expr) => self.render_return(expr, tail, &pad, out),
        }
    }

    pub(crate) fn render(&self, ir: &FlowIr, out: &mut Vec<String>) {
        let last_block = ir.blocks.len().saturating_sub(1);
        for (block_index, block) in ir.blocks.iter().enumerate() {
            let last_stmt = block.stmts.len().saturating_sub(1);
            for (stmt_index, stmt) in block.stmts.iter().enumerate() {
                let tail = block_index == last_block && stmt_index == last_stmt;
                self.render_stmt(stmt, tail, 0, out);
            }
        }
    }

    fn render_function(&self, helper: &IrFunction, out: &mut Vec<String>) {
        let params: Vec<String> = helper
            .params
            .iter()
            .map(|(name, ty)| format!("{name}: {ty}"))
            .collect();
        let ret = helper.return_type.trim();
        let arrow = if ret.is_empty() {
            String::new()
        } else {
            format!(" -> {ret}")
        };
        let prefix = match self.language {
            CodeLanguage::BPlus => "fn",
            CodeLanguage::Rust => "pub fn",
        };
        out.push(format!(
            "{prefix} {}({}){arrow} {{",
            helper.name,
            params.join(", ")
        ));
        let last = helper.stmts.len().saturating_sub(1);
        for (index, stmt) in helper.stmts.iter().enumerate() {
            let tail = self.language == CodeLanguage::Rust && index == last;
            self.render_stmt(stmt, tail, 1, out);
        }
        out.push("}".to_owned());
    }
}

pub fn ir_candidates(task: &AgentTask, plan: &TaskPlan) -> Vec<String> {
    let ir = &plan.ir;
    if !ir.has_program() {
        return Vec::new();
    }
    let mut body = Vec::new();
    let mut magic = BTreeMap::new();
    collect_magic(ir, &mut magic);
    let renderer = Renderer {
        language: task.language,
        ty: numeric_type(plan),
        magic,
        globals: ir.globals.iter().map(|(name, _, _)| name.clone()).collect(),
    };
    renderer.render(ir, &mut body);
    if body.is_empty() && plan.has_return() {
        if task.language == CodeLanguage::Rust {
            return Vec::new();
        }
        body.push(default_literal(&plan.return_type));
    }
    let mut top = const_lines(plan, task.language);
    top.extend(magic_lines(&renderer.magic, task.language, &renderer.ty));
    top.extend(global_lines(ir, task.language));
    for helper in &ir.helpers {
        let mut lines = Vec::new();
        renderer.render_function(helper, &mut lines);
        top.push(lines.join("\n"));
    }
    vec![assemble(task, &top, &body)]
}
