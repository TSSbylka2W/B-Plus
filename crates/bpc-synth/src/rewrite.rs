use crate::ast::{parse_expr_text, render_expr, strip};
use crate::rewrite_splice::{Edit, slice, splice};
use crate::unify::substitute;
use crate::SynthError;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    Block, Expr, ExprKind, FunctionItem, Item, ItemKind, SizeofOperand, StateItem, Stmt, StmtKind,
    TestItem,
};
use std::collections::BTreeMap;

pub fn substitute_source_call_site(
    source: &str,
    callee: &str,
    replacement: &Expr,
    params: &[String],
) -> Result<(String, usize), SynthError> {
    let program = bpc_parser::parse_program(source, "synth.bplus")
        .map_err(|error| SynthError::new(format!("parse failed: {error}")))?;
    let mut rewriter = Rewriter {
        source,
        callee,
        replacement,
        params,
        count: 0,
    };
    let mut edits = Vec::new();
    for item in program.items() {
        rewriter.item(item, &mut edits)?;
    }
    for test in program.tests() {
        rewriter.test(test, &mut edits)?;
    }
    if edits.is_empty() {
        return Ok((source.to_owned(), 0));
    }
    let end = u32::try_from(source.len())
        .map_err(|_| SynthError::new("source too large for byte spans"))?;
    let rewritten = splice(
        source,
        ByteSpan::saturating_new(0, end),
        &mut edits,
    )?;
    Ok((rewritten, rewriter.count))
}

struct Rewriter<'a> {
    source: &'a str,
    callee: &'a str,
    replacement: &'a Expr,
    params: &'a [String],
    count: usize,
}

impl Rewriter<'_> {
    fn matching<'b>(&self, expr: &'b Expr) -> Option<&'b [Expr]> {
        let ExprKind::Call { callee, args } = &expr.kind else {
            return None;
        };
        let ExprKind::Identifier(name) = &strip(callee).kind else {
            return None;
        };
        (name == self.callee && args.len() == self.params.len()).then_some(args.as_slice())
    }

    fn replace(&mut self, args: &[Expr]) -> Result<String, SynthError> {
        let mut bindings = BTreeMap::new();
        for (param, arg) in self.params.iter().zip(args) {
            let text = match self.expr_text(arg)? {
                Some(text) => text,
                None => slice(self.source, arg.span)?.to_owned(),
            };
            let parsed = parse_expr_text(&text).ok_or_else(|| {
                SynthError::new(format!("cannot parse substituted argument `{text}`"))
            })?;
            bindings.insert(param.clone(), parsed);
        }
        self.count = self.count.saturating_add(1);
        Ok(render_expr(&substitute(self.replacement, &bindings)))
    }

    fn expr_text(&mut self, expr: &Expr) -> Result<Option<String>, SynthError> {
        if let Some(args) = self.matching(expr) {
            return self.replace(args).map(Some);
        }
        let mut edits = Vec::new();
        self.push_expr_edits(expr, &mut edits)?;
        if edits.is_empty() {
            return Ok(None);
        }
        splice(self.source, expr.span, &mut edits).map(Some)
    }

    fn push_expr_edits(
        &mut self,
        expr: &Expr,
        edits: &mut Vec<Edit>,
    ) -> Result<(), SynthError> {
        if self.matching(expr).is_some() {
            let text = self.expr_text(expr)?;
            if let Some(text) = text {
                edits.push((expr.span, text));
            }
            return Ok(());
        }
        match &expr.kind {
            ExprKind::Literal(_)
            | ExprKind::Identifier(_)
            | ExprKind::Break
            | ExprKind::Continue => Ok(()),
            ExprKind::Binary { left, right, .. } => self.pair(left, right, edits),
            ExprKind::Unary { operand, .. }
            | ExprKind::Try(operand)
            | ExprKind::Paren(operand)
            | ExprKind::Cast { operand, .. } => self.push_expr_edits(operand, edits),
            ExprKind::Call { callee, args } => {
                self.push_expr_edits(callee, edits)?;
                self.exprs(args, edits)
            }
            ExprKind::Member { object, .. } => self.push_expr_edits(object, edits),
            ExprKind::Index { object, index } => self.pair(object, index, edits),
            ExprKind::Array(items) => self.exprs(items, edits),
            ExprKind::ArrayRepeat { element, .. } => self.push_expr_edits(element, edits),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.push_expr_edits(&field.value, edits)?;
                }
                Ok(())
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.push_expr_edits(condition, edits)?;
                self.block(then_branch, edits)?;
                if let Some(branch) = else_branch {
                    self.push_expr_edits(branch, edits)?;
                }
                Ok(())
            }
            ExprKind::Match { scrutinee, arms } => {
                self.push_expr_edits(scrutinee, edits)?;
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.push_expr_edits(guard, edits)?;
                    }
                    self.push_expr_edits(&arm.body, edits)?;
                }
                Ok(())
            }
            ExprKind::Block(block) => self.block(block, edits),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.push_expr_edits(start, edits)?;
                }
                if let Some(end) = end {
                    self.push_expr_edits(end, edits)?;
                }
                Ok(())
            }
            ExprKind::Assign { target, value, .. } => self.pair(target, value, edits),
            ExprKind::Return(Some(value)) => self.push_expr_edits(value, edits),
            ExprKind::Return(None) => Ok(()),
            ExprKind::Sizeof(SizeofOperand::Expr(inner))
            | ExprKind::Alignof(SizeofOperand::Expr(inner)) => self.push_expr_edits(inner, edits),
            ExprKind::Sizeof(SizeofOperand::Type(_))
            | ExprKind::Alignof(SizeofOperand::Type(_)) => Ok(()),
        }
    }

    fn pair(&mut self, left: &Expr, right: &Expr, edits: &mut Vec<Edit>) -> Result<(), SynthError> {
        self.push_expr_edits(left, edits)?;
        self.push_expr_edits(right, edits)
    }

    fn exprs(&mut self, exprs: &[Expr], edits: &mut Vec<Edit>) -> Result<(), SynthError> {
        for expr in exprs {
            self.push_expr_edits(expr, edits)?;
        }
        Ok(())
    }

    fn block(&mut self, block: &Block, edits: &mut Vec<Edit>) -> Result<(), SynthError> {
        for stmt in &block.statements {
            self.stmt(stmt, edits)?;
        }
        Ok(())
    }

    fn stmt(&mut self, stmt: &Stmt, edits: &mut Vec<Edit>) -> Result<(), SynthError> {
        match &stmt.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    self.push_expr_edits(init, edits)?;
                }
                Ok(())
            }
            StmtKind::Expr(expr) => self.push_expr_edits(expr, edits),
            StmtKind::ForRange(for_range) => {
                self.push_expr_edits(&for_range.start, edits)?;
                self.push_expr_edits(&for_range.end, edits)?;
                self.block(&for_range.body, edits)
            }
            StmtKind::ForC(for_c) => {
                self.stmt(&for_c.init, edits)?;
                self.push_expr_edits(&for_c.condition, edits)?;
                self.stmt(&for_c.step, edits)?;
                self.block(&for_c.body, edits)
            }
            StmtKind::While { condition, body } => {
                self.push_expr_edits(condition, edits)?;
                self.block(body, edits)
            }
            StmtKind::Loop(body) => self.block(body, edits),
        }
    }

    fn function(&mut self, function: &FunctionItem, edits: &mut Vec<Edit>) -> Result<(), SynthError> {
        for clause in &function.clauses {
            self.push_expr_edits(&clause.expr, edits)?;
        }
        self.block(&function.body, edits)
    }

    fn state(&mut self, state: &StateItem, edits: &mut Vec<Edit>) -> Result<(), SynthError> {
        for member in &state.members {
            match member {
                bpc_parser::ast::StateMember::Var(stmt) => self.stmt(stmt, edits)?,
                bpc_parser::ast::StateMember::Entry(block)
                | bpc_parser::ast::StateMember::Exit(block) => self.block(block, edits)?,
                bpc_parser::ast::StateMember::Transition(transition) => {
                    if let Some(timeout) = &transition.timeout {
                        self.push_expr_edits(timeout, edits)?;
                    }
                    if let Some(guard) = &transition.guard {
                        self.push_expr_edits(guard, edits)?;
                    }
                    if let Some(body) = &transition.body {
                        self.block(body, edits)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn item(&mut self, item: &Item, edits: &mut Vec<Edit>) -> Result<(), SynthError> {
        match &item.kind {
            ItemKind::Function(function) => self.function(function, edits),
            ItemKind::Impl(implementation) => {
                for method in &implementation.methods {
                    self.function(method, edits)?;
                }
                Ok(())
            }
            ItemKind::State(state) => self.state(state, edits),
            ItemKind::Entry(entry) => self.block(&entry.body, edits),
            ItemKind::Fire(fire) => self.exprs(&fire.args, edits),
            ItemKind::Pipeline(pipeline) => {
                for resource in &pipeline.resources {
                    for stmt in &resource.statements {
                        self.stmt(stmt, edits)?;
                    }
                }
                for pass in &pipeline.passes {
                    for stmt in &pass.statements {
                        self.stmt(stmt, edits)?;
                    }
                }
                Ok(())
            }
            ItemKind::Global(stmt) => self.stmt(stmt, edits),
            ItemKind::Struct(_)
            | ItemKind::Enum(_)
            | ItemKind::Trait(_)
            | ItemKind::Import(_) => Ok(()),
        }
    }

    fn test(&mut self, test: &TestItem, edits: &mut Vec<Edit>) -> Result<(), SynthError> {
        self.block(&test.body, edits)
    }
}
