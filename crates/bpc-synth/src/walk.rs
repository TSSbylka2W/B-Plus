use crate::ast::strip;
use crate::unify::substitute;
use bpc_parser::ast::{
    Block, Expr, ExprKind, FieldInit, ItemKind, MatchArm, Program, SizeofOperand, Stmt, StmtKind,
};
use std::collections::BTreeMap;

pub fn substitute_call_site(
    program: &Program,
    callee: &str,
    replacement: &Expr,
    params: &[String],
) -> (Program, usize) {
    let mut walker = Walker {
        callee,
        replacement,
        params,
        count: 0,
    };
    let items = program
        .items()
        .iter()
        .map(|item| {
            let mut item = item.clone();
            if let ItemKind::Function(function) = &mut item.kind {
                function.body = walker.block(&function.body);
            }
            item
        })
        .collect();
    let tests = program
        .tests()
        .iter()
        .map(|test| {
            let mut test = test.clone();
            test.body = walker.block(&test.body);
            test
        })
        .collect();
    let rebuilt = Program::new(items)
        .with_tests(tests)
        .with_forbid_unsafe(program.forbid_unsafe());
    (rebuilt, walker.count)
}

struct Walker<'a> {
    callee: &'a str,
    replacement: &'a Expr,
    params: &'a [String],
    count: usize,
}

impl Walker<'_> {
    fn block(&mut self, block: &Block) -> Block {
        Block {
            statements: block
                .statements
                .iter()
                .map(|stmt| self.stmt(stmt))
                .collect(),
            span: block.span,
        }
    }

    fn stmt(&mut self, stmt: &Stmt) -> Stmt {
        let kind = match &stmt.kind {
            StmtKind::Let(let_stmt) => {
                let mut let_stmt = let_stmt.clone();
                let_stmt.init = let_stmt.init.as_ref().map(|init| self.expr(init));
                StmtKind::Let(let_stmt)
            }
            StmtKind::Expr(expr) => StmtKind::Expr(self.expr(expr)),
            StmtKind::ForRange(for_range) => {
                let mut for_range = for_range.clone();
                for_range.start = self.expr(&for_range.start);
                for_range.end = self.expr(&for_range.end);
                for_range.body = self.block(&for_range.body);
                StmtKind::ForRange(for_range)
            }
            StmtKind::ForC(for_c) => {
                let mut for_c = for_c.clone();
                for_c.init = Box::new(self.stmt(&for_c.init));
                for_c.condition = self.expr(&for_c.condition);
                for_c.step = Box::new(self.stmt(&for_c.step));
                for_c.body = self.block(&for_c.body);
                StmtKind::ForC(for_c)
            }
            StmtKind::While { condition, body } => StmtKind::While {
                condition: self.expr(condition),
                body: self.block(body),
            },
            StmtKind::Loop(body) => StmtKind::Loop(self.block(body)),
        };
        Stmt {
            kind,
            span: stmt.span,
        }
    }

    fn expr(&mut self, expr: &Expr) -> Expr {
        let rebuilt = match &expr.kind {
            ExprKind::Identifier(_)
            | ExprKind::Literal(_)
            | ExprKind::Break
            | ExprKind::Continue => expr.kind.clone(),
            ExprKind::Binary { op, left, right } => ExprKind::Binary {
                op: *op,
                left: Box::new(self.expr(left)),
                right: Box::new(self.expr(right)),
            },
            ExprKind::Unary { op, operand } => ExprKind::Unary {
                op: *op,
                operand: Box::new(self.expr(operand)),
            },
            ExprKind::Call { callee, args } => {
                if let ExprKind::Identifier(name) = &strip(callee).kind
                    && name == self.callee
                    && args.len() == self.params.len()
                {
                    let bindings: BTreeMap<String, Expr> = self
                        .params
                        .iter()
                        .cloned()
                        .zip(args.iter().map(|arg| self.expr(arg)))
                        .collect();
                    self.count += 1;
                    return substitute(self.replacement, &bindings);
                }
                ExprKind::Call {
                    callee: Box::new(self.expr(callee)),
                    args: args.iter().map(|arg| self.expr(arg)).collect(),
                }
            }
            ExprKind::Member { object, name } => ExprKind::Member {
                object: Box::new(self.expr(object)),
                name: name.clone(),
            },
            ExprKind::Index { object, index } => ExprKind::Index {
                object: Box::new(self.expr(object)),
                index: Box::new(self.expr(index)),
            },
            ExprKind::Array(items) => self.array_expr(items),
            ExprKind::ArrayRepeat { element, count } => ExprKind::ArrayRepeat {
                element: Box::new(self.expr(element)),
                count: *count,
            },
            ExprKind::StructLiteral { name, fields } => ExprKind::StructLiteral {
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|field| FieldInit {
                        name: field.name.clone(),
                        value: self.expr(&field.value),
                    })
                    .collect(),
            },
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => ExprKind::If {
                condition: Box::new(self.expr(condition)),
                then_branch: self.block(then_branch),
                else_branch: else_branch
                    .as_ref()
                    .map(|branch| Box::new(self.expr(branch))),
            },
            ExprKind::Match { scrutinee, arms } => self.match_expr(scrutinee, arms),
            ExprKind::Block(block) => ExprKind::Block(self.block(block)),
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => ExprKind::Range {
                start: start.as_ref().map(|item| Box::new(self.expr(item))),
                end: end.as_ref().map(|item| Box::new(self.expr(item))),
                inclusive: *inclusive,
            },
            ExprKind::Assign { target, op, value } => ExprKind::Assign {
                target: Box::new(self.expr(target)),
                op: *op,
                value: Box::new(self.expr(value)),
            },
            ExprKind::Return(value) => {
                ExprKind::Return(value.as_ref().map(|item| Box::new(self.expr(item))))
            }
            ExprKind::Try(inner) => ExprKind::Try(Box::new(self.expr(inner))),
            ExprKind::Sizeof(operand) => ExprKind::Sizeof(self.sizeof(operand)),
            ExprKind::Alignof(operand) => ExprKind::Alignof(self.sizeof(operand)),
            ExprKind::Cast { operand, target } => ExprKind::Cast {
                operand: Box::new(self.expr(operand)),
                target: target.clone(),
            },
            ExprKind::Paren(inner) => ExprKind::Paren(Box::new(self.expr(inner))),
        };
        Expr {
            kind: rebuilt,
            span: expr.span,
            named_arguments: expr.named_arguments.clone(),
        }
    }

    fn array_expr(&mut self, items: &[Expr]) -> ExprKind {
        ExprKind::Array(items.iter().map(|item| self.expr(item)).collect())
    }

    fn match_expr(&mut self, scrutinee: &Expr, arms: &[MatchArm]) -> ExprKind {
        ExprKind::Match {
            scrutinee: Box::new(self.expr(scrutinee)),
            arms: arms
                .iter()
                .map(|arm| MatchArm {
                    pattern: arm.pattern.clone(),
                    guard: arm.guard.as_ref().map(|guard| self.expr(guard)),
                    body: self.expr(&arm.body),
                    span: arm.span,
                })
                .collect(),
        }
    }

    fn sizeof(&mut self, operand: &SizeofOperand) -> SizeofOperand {
        match operand {
            SizeofOperand::Type(ty) => SizeofOperand::Type(ty.clone()),
            SizeofOperand::Expr(expr) => SizeofOperand::Expr(Box::new(self.expr(expr))),
        }
    }
}
