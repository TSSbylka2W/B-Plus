use super::Rules;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    Block, Expr, ExprKind, FunctionItem, Literal, MatchArm, Stmt, StmtKind, UnaryOp,
};
use bpc_resolver::DefKind;

const MAX_HEAP_BUDGET: i128 = 16 * 1024 * 1024;

struct Walk {
    total: i128,
    loop_depth: u32,
    unproven: bool,
    looped: bool,
}

impl Rules<'_> {
    pub(super) fn check_heap_budget(&mut self, function: &FunctionItem, item_span: ByteSpan) {
        let mut attributes = function
            .attributes
            .iter()
            .filter(|attribute| attribute.name == "heap_budget");
        let Some(attribute) = attributes.next() else {
            return;
        };
        let duplicate = attributes.next().is_some();
        let budget = attribute
            .arg
            .as_deref()
            .and_then(|arg| arg.replace('_', "").parse::<i128>().ok());
        let Some(limit) = budget.filter(|_| !duplicate) else {
            self.report(
                "E0462",
                format!(
                    "function `{}` has an invalid `#[heap_budget(...)]` bound",
                    function.name
                ),
                attribute.span,
                &format!("use one `#[heap_budget(N)]` attribute with 1 <= N <= {MAX_HEAP_BUDGET}"),
            );
            return;
        };
        if !(1..=MAX_HEAP_BUDGET).contains(&limit) {
            self.report(
                "E0462",
                format!(
                    "function `{}` has an invalid `#[heap_budget(...)]` bound",
                    function.name
                ),
                attribute.span,
                &format!("use one `#[heap_budget(N)]` attribute with 1 <= N <= {MAX_HEAP_BUDGET}"),
            );
            return;
        }
        let mut walk = Walk {
            total: 0,
            loop_depth: 0,
            unproven: false,
            looped: false,
        };
        self.walk_heap_block(&function.body, &mut walk);
        if walk.unproven {
            self.report(
                "E0462",
                format!(
                    "heap use in `{}` cannot be proven within its {limit}-byte `#[heap_budget]`",
                    function.name
                ),
                item_span,
                "allocate with a constant size and keep allocations out of loops",
            );
        } else if walk.total > limit {
            self.report(
                "E0462",
                format!(
                    "function `{}` can allocate {} bytes, above its {limit}-byte `#[heap_budget]`",
                    function.name, walk.total
                ),
                item_span,
                "reduce constant allocation sizes or raise the `#[heap_budget(N)]` bound",
            );
        }
        if walk.looped {
            self.report(
                "E0462",
                format!(
                    "heap allocation inside a loop in `{}` cannot be bounded by `#[heap_budget]`",
                    function.name
                ),
                item_span,
                "move allocations outside the loop or use a fixed pool",
            );
        }
    }

    fn walk_heap_block(&self, block: &Block, walk: &mut Walk) {
        for statement in &block.statements {
            self.walk_heap_stmt(statement, walk);
        }
    }

    fn walk_heap_stmt(&self, statement: &Stmt, walk: &mut Walk) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    self.walk_heap_expr(init, walk);
                }
            }
            StmtKind::Expr(expr) => self.walk_heap_expr(expr, walk),
            StmtKind::ForRange(for_range) => {
                self.walk_heap_expr(&for_range.start, walk);
                self.walk_heap_expr(&for_range.end, walk);
                self.walk_loop(&for_range.body, walk);
            }
            StmtKind::ForC(for_c) => {
                self.walk_heap_stmt(&for_c.init, walk);
                self.walk_heap_expr(&for_c.condition, walk);
                self.walk_heap_stmt(&for_c.step, walk);
                self.walk_loop(&for_c.body, walk);
            }
            StmtKind::While { condition, body } => {
                self.walk_heap_expr(condition, walk);
                self.walk_loop(body, walk);
            }
            StmtKind::Loop(body) => self.walk_loop(body, walk),
        }
    }

    fn walk_loop(&self, body: &Block, walk: &mut Walk) {
        walk.loop_depth += 1;
        self.walk_heap_block(body, walk);
        walk.loop_depth -= 1;
    }

    fn walk_heap_expr(&self, expr: &Expr, walk: &mut Walk) {
        match &expr.kind {
            ExprKind::Call { callee, args } => {
                if let ExprKind::Identifier(name) = &callee.kind
                    && self
                        .index
                        .ref_at(callee.span)
                        .and_then(|id| self.def_kind(id))
                        == Some(DefKind::BuiltinFunction)
                    && matches!(name.as_str(), "mem_alloc" | "mem_alloc_zeroed")
                {
                    match args.first().and_then(const_int) {
                        Some(size) if size >= 0 && walk.loop_depth == 0 => walk.total += size,
                        _ if walk.loop_depth > 0 => walk.looped = true,
                        _ => walk.unproven = true,
                    }
                }
                self.walk_heap_expr(callee, walk);
                for arg in args {
                    self.walk_heap_expr(arg, walk);
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.walk_heap_expr(left, walk);
                self.walk_heap_expr(right, walk);
            }
            ExprKind::Unary { operand, .. } => self.walk_heap_expr(operand, walk),
            ExprKind::Member { object, .. } => self.walk_heap_expr(object, walk),
            ExprKind::Index { object, index } => {
                self.walk_heap_expr(object, walk);
                self.walk_heap_expr(index, walk);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.walk_heap_expr(element, walk);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.walk_heap_expr(element, walk),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.walk_heap_expr(&field.value, walk);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.walk_heap_expr(condition, walk);
                self.walk_heap_block(then_branch, walk);
                if let Some(branch) = else_branch {
                    self.walk_heap_expr(branch, walk);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.walk_heap_expr(scrutinee, walk);
                for arm in arms {
                    self.walk_heap_arm(arm, walk);
                }
            }
            ExprKind::Block(block) => self.walk_heap_block(block, walk),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.walk_heap_expr(start, walk);
                }
                if let Some(end) = end {
                    self.walk_heap_expr(end, walk);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.walk_heap_expr(target, walk);
                self.walk_heap_expr(value, walk);
            }
            ExprKind::Return(Some(value)) => self.walk_heap_expr(value, walk),
            ExprKind::Try(inner)
            | ExprKind::Paren(inner)
            | ExprKind::Cast { operand: inner, .. } => self.walk_heap_expr(inner, walk),
            _ => {}
        }
    }

    fn walk_heap_arm(&self, arm: &MatchArm, walk: &mut Walk) {
        if let Some(guard) = &arm.guard {
            self.walk_heap_expr(guard, walk);
        }
        self.walk_heap_expr(&arm.body, walk);
    }
}

fn const_int(expr: &Expr) -> Option<i128> {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text)) => text.replace('_', "").parse::<i128>().ok(),
        ExprKind::Paren(inner) => const_int(inner),
        ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => const_int(operand).map(|value| -value),
        ExprKind::Binary { op, left, right } => {
            let left = const_int(left)?;
            let right = const_int(right)?;
            match op {
                bpc_parser::ast::BinaryOp::Add => left.checked_add(right),
                bpc_parser::ast::BinaryOp::Subtract => left.checked_sub(right),
                bpc_parser::ast::BinaryOp::Multiply => left.checked_mul(right),
                _ => None,
            }
        }
        _ => None,
    }
}
