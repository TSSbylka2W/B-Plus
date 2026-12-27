use super::{Context, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{
    BinaryOp, Block, Expr, ExprKind, ItemKind, MatchArm, SizeofOperand, Stmt, StmtKind,
};

const MAX_DEPTH: usize = 3;
const MAX_BRANCHES: usize = 12;

struct Metrics {
    depth: usize,
    max_depth: usize,
    branches: usize,
}

impl Metrics {
    const fn new() -> Self {
        Self {
            depth: 0,
            max_depth: 0,
            branches: 0,
        }
    }

    fn enter(&mut self) {
        self.depth += 1;
        if self.depth > self.max_depth {
            self.max_depth = self.depth;
        }
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }
}

fn expr_metrics(expr: &Expr, m: &mut Metrics) {
    match &expr.kind {
        ExprKind::Literal(_)
        | ExprKind::Identifier(_)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Sizeof(SizeofOperand::Type(_))
        | ExprKind::Alignof(SizeofOperand::Type(_)) => {}
        ExprKind::Binary { op, left, right } => {
            if matches!(op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr) {
                m.branches += 1;
            }
            expr_metrics(left, m);
            expr_metrics(right, m);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Paren(operand)
        | ExprKind::Try(operand)
        | ExprKind::Cast { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        }
        | ExprKind::ArrayRepeat {
            element: operand, ..
        } => expr_metrics(operand, m),
        ExprKind::Call { callee, args } => {
            expr_metrics(callee, m);
            for arg in args {
                expr_metrics(arg, m);
            }
        }
        ExprKind::Index { object, index } => {
            expr_metrics(object, m);
            expr_metrics(index, m);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                expr_metrics(element, m);
            }
        }
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                expr_metrics(&field.value, m);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                expr_metrics(start, m);
            }
            if let Some(end) = end {
                expr_metrics(end, m);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            expr_metrics(target, m);
            expr_metrics(value, m);
        }
        ExprKind::Return(value) => {
            if let Some(value) = value {
                expr_metrics(value, m);
            }
        }
        ExprKind::Sizeof(SizeofOperand::Expr(inner))
        | ExprKind::Alignof(SizeofOperand::Expr(inner)) => expr_metrics(inner, m),
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            m.branches += 1;
            expr_metrics(condition, m);
            m.enter();
            block_metrics(then_branch, m);
            m.leave();
            if let Some(branch) = else_branch {
                m.enter();
                if let ExprKind::Block(block) = &branch.kind {
                    block_metrics(block, m);
                } else {
                    expr_metrics(branch, m);
                }
                m.leave();
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            expr_metrics(scrutinee, m);
            m.branches += arms.len();
            for arm in arms {
                arm_metrics(arm, m);
            }
        }
        ExprKind::Block(block) => {
            m.enter();
            block_metrics(block, m);
            m.leave();
        }
    }
}

fn arm_metrics(arm: &MatchArm, m: &mut Metrics) {
    m.enter();
    if let Some(guard) = &arm.guard {
        expr_metrics(guard, m);
    }
    if let ExprKind::Block(block) = &arm.body.kind {
        block_metrics(block, m);
    } else {
        expr_metrics(&arm.body, m);
    }
    m.leave();
}

fn nested_block(block: &Block, m: &mut Metrics) {
    m.enter();
    block_metrics(block, m);
    m.leave();
}

fn stmt_metrics(statement: &Stmt, m: &mut Metrics) {
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &let_stmt.init {
                expr_metrics(init, m);
            }
        }
        StmtKind::Expr(expr) => expr_metrics(expr, m),
        StmtKind::ForRange(for_range) => {
            m.branches += 1;
            expr_metrics(&for_range.start, m);
            expr_metrics(&for_range.end, m);
            nested_block(&for_range.body, m);
        }
        StmtKind::ForC(for_c) => {
            m.branches += 1;
            stmt_metrics(&for_c.init, m);
            expr_metrics(&for_c.condition, m);
            stmt_metrics(&for_c.step, m);
            nested_block(&for_c.body, m);
        }
        StmtKind::While { condition, body } => {
            m.branches += 1;
            expr_metrics(condition, m);
            nested_block(body, m);
        }
        StmtKind::Loop(body) => {
            m.branches += 1;
            nested_block(body, m);
        }
    }
}

fn block_metrics(block: &Block, m: &mut Metrics) {
    for statement in &block.statements {
        stmt_metrics(statement, m);
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    for item in ctx.program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        let mut metrics = Metrics::new();
        block_metrics(&function.body, &mut metrics);
        if metrics.max_depth > MAX_DEPTH {
            push(
                ctx,
                out,
                "E0535",
                format!(
                    "function `{}` nests control flow {} levels deep (limit {MAX_DEPTH})",
                    function.name, metrics.max_depth
                ),
                item.span,
                "flatten the spaghetti: extract pure helper functions or use `when ... otherwise` chains",
            );
        }
        if metrics.branches > MAX_BRANCHES {
            push(
                ctx,
                out,
                "E0535",
                format!(
                    "function `{}` has cyclomatic complexity {} (limit {MAX_BRANCHES})",
                    function.name, metrics.branches
                ),
                item.span,
                "split the decision tree into small `pure fn` helpers composed with `then`",
            );
        }
    }
}
