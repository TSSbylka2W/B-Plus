use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{Block, Expr, ExprKind, Literal, Stmt, StmtKind, TypeExpr, UnaryOp};

fn strip(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) => strip(inner),
        _ => expr,
    }
}

fn is_zero(expr: &Expr) -> bool {
    match &strip(expr).kind {
        ExprKind::Literal(Literal::Int(text)) => text.replace('_', "") == "0",
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => is_zero(operand),
        _ => false,
    }
}

fn returns_option(ty: &TypeExpr) -> bool {
    match ty {
        TypeExpr::Named(name) => name.contains("Option") || name.contains("Result"),
        _ => false,
    }
}

fn returns_integer(ty: &TypeExpr) -> bool {
    matches!(
        ty,
        TypeExpr::Named(name)
            if matches!(
                name.as_str(),
                "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize" | "isize"
            )
    ) || matches!(ty, TypeExpr::Range { .. })
}

struct Scan<'a, 'b> {
    ctx: &'a Context<'b>,
    function_name: &'a str,
    out: &'a mut Vec<Diagnostic>,
}

impl Scan<'_, '_> {
    fn report(&mut self, expr: &Expr) {
        push(
            self.ctx,
            self.out,
            "E0583",
            format!(
                "`{}` returns bare `0` on a validation-failure path where 0 is a valid hardware/data value",
                self.function_name
            ),
            expr.span,
            "return an explicit status instead: change the return type to `Option<i64>` and return `Option::<i64>.None` on invalid input (reserving `Option::<i64>.Some(0)` for a real zero), or add a separate error flag/status",
        );
    }

    fn block(&mut self, block: &Block, conditional: bool) {
        for statement in &block.statements {
            self.stmt(statement, conditional);
        }
    }

    fn stmt(&mut self, statement: &Stmt, conditional: bool) {
        let body = match &statement.kind {
            StmtKind::Let(binding) => {
                if let Some(init) = &binding.init {
                    self.expr(init, conditional);
                }
                return;
            }
            StmtKind::Expr(expr) => {
                self.expr(expr, conditional);
                return;
            }
            StmtKind::ForRange(for_range) => &for_range.body,
            StmtKind::ForC(for_c) => &for_c.body,
            StmtKind::While { body, .. } | StmtKind::Loop(body) => body,
        };
        self.block(body, true);
    }

    fn expr(&mut self, expr: &Expr, conditional: bool) {
        match &expr.kind {
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.expr(condition, conditional);
                self.block(then_branch, true);
                if let Some(branch) = else_branch {
                    self.expr(branch, true);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee, conditional);
                for arm in arms {
                    self.expr(&arm.body, true);
                }
            }
            ExprKind::Block(block) => self.block(block, conditional),
            ExprKind::Return(Some(value)) => {
                if conditional && is_zero(value) {
                    self.report(expr);
                }
                self.expr(value, conditional);
            }
            ExprKind::Binary { left, right, .. } => {
                self.expr(left, conditional);
                self.expr(right, conditional);
            }
            ExprKind::Unary { operand, .. }
            | ExprKind::Paren(operand)
            | ExprKind::Try(operand)
            | ExprKind::Cast { operand, .. } => self.expr(operand, conditional),
            ExprKind::Member { object, .. } => self.expr(object, conditional),
            ExprKind::Call { callee, args } => {
                self.expr(callee, conditional);
                for arg in args {
                    self.expr(arg, conditional);
                }
            }
            ExprKind::Index { object, index } => {
                self.expr(object, conditional);
                self.expr(index, conditional);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.expr(element, conditional);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.expr(element, conditional),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.expr(&field.value, conditional);
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.expr(start, conditional);
                }
                if let Some(end) = end {
                    self.expr(end, conditional);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.expr(target, conditional);
                self.expr(value, conditional);
            }
            _ => {}
        }
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _| {
        if !function.name.ends_with("_read")
            || returns_option(&function.return_type)
            || !returns_integer(&function.return_type)
        {
            return;
        }
        let mut scan = Scan {
            ctx,
            function_name: &function.name,
            out,
        };
        scan.block(&function.body, false);
    });
}
