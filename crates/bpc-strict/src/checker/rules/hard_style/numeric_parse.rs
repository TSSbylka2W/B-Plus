use super::numeric_parse_scan::{Scan, constants, value_of};
use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::{BinaryOp, Block, Expr, ExprKind, StmtKind};
use std::collections::BTreeMap;

pub(super) const ZERO_DIGIT: i128 = 48;
pub(super) const NINE_DIGIT: i128 = 57;
pub(super) const DECIMAL_BASE: i128 = 10;

const CHECKED_CALLS: [&str; 8] = [
    "checked_mul_i64",
    "checked_add_i64",
    "saturating_mul_i64",
    "saturating_add_i64",
    "parse_i64",
    "checked_mul_i64_ok",
    "checked_add_i64_ok",
    "__builtin_checked_mul_i64",
];

struct Checker<'a, 'b> {
    ctx: &'a Context<'b>,
    constants: &'a BTreeMap<String, i128>,
    out: &'a mut Vec<Diagnostic>,
    loop_depth: u32,
}

impl Checker<'_, '_> {
    fn digit_like(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Identifier(name) => {
                let lower = name.to_ascii_lowercase();
                lower.contains("digit")
            }
            ExprKind::Paren(inner) => self.digit_like(inner),
            ExprKind::Binary {
                op: BinaryOp::Subtract,
                left,
                right,
            } => {
                value_of(right, self.constants) == Some(ZERO_DIGIT)
                    || value_of(left, self.constants) == Some(ZERO_DIGIT)
                    || self.digit_like(left)
            }
            ExprKind::Call { callee, .. } => matches!(
                &callee.kind,
                ExprKind::Identifier(name) if name.to_ascii_lowercase().contains("digit")
            ),
            _ => false,
        }
    }

    fn check_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Call { callee, args } => {
                if let ExprKind::Identifier(name) = &callee.kind
                    && CHECKED_CALLS.contains(&name.as_str())
                {
                    return;
                }
                self.check_expr(callee);
                for arg in args {
                    self.check_expr(arg);
                }
                return;
            }
            ExprKind::Binary { op, left, right } => {
                if *op == BinaryOp::Multiply
                    && (value_of(left, self.constants) == Some(DECIMAL_BASE)
                        || value_of(right, self.constants) == Some(DECIMAL_BASE))
                {
                    push(
                        self.ctx,
                        self.out,
                        "E0574",
                        "raw `* 10` accumulation in a numeric parser is forbidden; it overflows i64"
                            .to_owned(),
                        expr.span,
                        "accumulate with `checked_mul_i64(accumulated, 10)` and `checked_add_i64(...)`, or call `parse_i64` from `std/option.bplus`",
                    );
                }
                if *op == BinaryOp::Add && (self.digit_like(left) || self.digit_like(right)) {
                    push(
                        self.ctx,
                        self.out,
                        "E0574",
                        "raw `+ digit` accumulation in a numeric parser is forbidden; it overflows i64"
                            .to_owned(),
                        expr.span,
                        "use `checked_add_i64(accumulated, digit)` from `std/limits.bplus` and return an error when `ok` is false",
                    );
                }
            }
            ExprKind::Break if self.loop_depth > 0 => {
                push(
                    self.ctx,
                    self.out,
                    "E0574",
                    "`break` on a non-digit character in a numeric parser silently accepts garbage tails like `123abc`"
                        .to_owned(),
                    expr.span,
                    "return a parse error when a non-digit appears inside the number, or accept a delimiter only after an explicit boundary check",
                );
            }
            _ => {}
        }
        self.check_children(expr);
    }

    fn check_children(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Binary { left, right, .. } => {
                self.check_expr(left);
                self.check_expr(right);
            }
            ExprKind::Unary { operand, .. }
            | ExprKind::Member {
                object: operand, ..
            }
            | ExprKind::Try(operand)
            | ExprKind::Cast { operand, .. }
            | ExprKind::Paren(operand) => self.check_expr(operand),
            ExprKind::Call { callee, args } => {
                self.check_expr(callee);
                for arg in args {
                    self.check_expr(arg);
                }
            }
            ExprKind::Index { object, index } => {
                self.check_expr(object);
                self.check_expr(index);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.check_expr(element);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.check_expr(element),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.check_expr(&field.value);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.check_expr(condition);
                self.check_block(then_branch);
                if let Some(branch) = else_branch {
                    self.check_expr(branch);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.check_expr(scrutinee);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.check_expr(guard);
                    }
                    self.check_expr(&arm.body);
                }
            }
            ExprKind::Block(block) => self.check_block(block),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.check_expr(start);
                }
                if let Some(end) = end {
                    self.check_expr(end);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.check_expr(target);
                self.check_expr(value);
            }
            ExprKind::Return(Some(value)) => self.check_expr(value),
            _ => {}
        }
    }

    fn check_block(&mut self, block: &Block) {
        for statement in &block.statements {
            match &statement.kind {
                StmtKind::Let(binding) => {
                    if let Some(init) = &binding.init {
                        self.check_expr(init);
                    }
                }
                StmtKind::Expr(expr) => self.check_expr(expr),
                StmtKind::ForRange(for_range) => {
                    self.check_expr(&for_range.start);
                    self.check_expr(&for_range.end);
                    self.loop_depth += 1;
                    self.check_block(&for_range.body);
                    self.loop_depth -= 1;
                }
                StmtKind::ForC(for_c) => {
                    self.check_expr(&for_c.condition);
                    self.loop_depth += 1;
                    self.check_block(&for_c.body);
                    self.loop_depth -= 1;
                }
                StmtKind::While { condition, body } => {
                    self.check_expr(condition);
                    self.loop_depth += 1;
                    self.check_block(body);
                    self.loop_depth -= 1;
                }
                StmtKind::Loop(body) => {
                    self.loop_depth += 1;
                    self.check_block(body);
                    self.loop_depth -= 1;
                }
            }
        }
    }
}

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    let constants = constants(ctx);
    each_function(ctx.program, &mut |function, _| {
        let scan = Scan {
            constants: &constants,
        };
        if !scan.block_is_numeric(&function.body) {
            return;
        }
        let mut checker = Checker {
            ctx,
            constants: &constants,
            out,
            loop_depth: 0,
        };
        checker.check_block(&function.body);
    });
}
