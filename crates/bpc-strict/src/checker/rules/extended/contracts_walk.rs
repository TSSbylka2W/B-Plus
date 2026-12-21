use super::Context;
use super::contracts::refine_condition;
use super::helpers::function_env;
use super::interval::{self, Env};
use bpc_parser::ast::{
    AssignOp, Block, ContractClause, ContractKind, Expr, ExprKind, ItemKind, Stmt, StmtKind,
};
use bpc_resolver::DefKind;
use std::collections::BTreeMap;

pub(super) fn check_program(ctx: &Context<'_>, out: &mut Vec<bpc_diagnostics::Diagnostic>) {
    let mut walker = Walker { ctx, out };
    for item in ctx.program.items() {
        match &item.kind {
            ItemKind::Function(function) => {
                let env = function_env(function);
                walker.walk_block(&function.body, env);
            }
            ItemKind::Entry(entry) => walker.walk_block(&entry.body, BTreeMap::new()),
            ItemKind::Global(statement) => walker.walk_stmt(statement, &mut BTreeMap::new()),
            ItemKind::State(state) => {
                let mut base = BTreeMap::new();
                for member in &state.members {
                    if let bpc_parser::ast::StateMember::Var(statement) = member {
                        walker.walk_stmt(statement, &mut base);
                    }
                }
                for member in &state.members {
                    let mut env = base.clone();
                    match member {
                        bpc_parser::ast::StateMember::Var(_) => {}
                        bpc_parser::ast::StateMember::Entry(block)
                        | bpc_parser::ast::StateMember::Exit(block) => {
                            walker.walk_block(block, env);
                        }
                        bpc_parser::ast::StateMember::Transition(transition) => {
                            if let Some(guard) = &transition.guard {
                                walker.walk_expr(guard, &mut env);
                            }
                            if let Some(body) = &transition.body {
                                walker.walk_block(body, env);
                            }
                        }
                    }
                }
            }
            ItemKind::Pipeline(pipeline) => {
                for resource in &pipeline.resources {
                    let mut env = BTreeMap::new();
                    for statement in &resource.statements {
                        walker.walk_stmt(statement, &mut env);
                    }
                }
                for pass in &pipeline.passes {
                    let mut env = BTreeMap::new();
                    for statement in &pass.statements {
                        walker.walk_stmt(statement, &mut env);
                    }
                }
            }
            ItemKind::Fire(fire) => {
                let mut env = BTreeMap::new();
                for arg in &fire.args {
                    walker.walk_expr(arg, &mut env);
                }
            }
            _ => {}
        }
    }
}

struct Walker<'a, 'b> {
    ctx: &'a Context<'b>,
    out: &'a mut Vec<bpc_diagnostics::Diagnostic>,
}

impl Walker<'_, '_> {
    fn walk_block(&mut self, block: &Block, mut env: Env) {
        for statement in &block.statements {
            self.walk_stmt(statement, &mut env);
        }
    }

    fn walk_stmt(&mut self, statement: &Stmt, env: &mut Env) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    self.walk_expr(init, env);
                    if let Some(ty) = &let_stmt.ty {
                        if let Some(interval) = interval::interval_of_type(ty) {
                            env.insert(let_stmt.name.clone(), interval);
                        }
                    } else if let Some(interval) = interval::eval_expr(init, env) {
                        env.insert(let_stmt.name.clone(), interval);
                    }
                } else if let Some(ty) = &let_stmt.ty
                    && let Some(interval) = interval::interval_of_type(ty)
                {
                    env.insert(let_stmt.name.clone(), interval);
                }
            }
            StmtKind::Expr(expr) => self.walk_expr(expr, env),
            StmtKind::ForRange(for_range) => {
                self.walk_expr(&for_range.start, env);
                self.walk_expr(&for_range.end, env);
                let mut inner = env.clone();
                if let (Some(start), Some(end)) = (
                    interval::eval_expr(&for_range.start, env),
                    interval::eval_expr(&for_range.end, env),
                ) {
                    let hi = end
                        .const_hi()
                        .map_or(super::super::domain::Bound::PosInf, |value| {
                            let value = if for_range.inclusive {
                                value
                            } else {
                                value - 1
                            };
                            super::super::domain::Bound::Const(value)
                        });
                    inner.insert(
                        for_range.name.clone(),
                        super::super::domain::Interval { lo: start.lo, hi },
                    );
                }
                self.walk_block(&for_range.body, inner);
            }
            StmtKind::ForC(for_c) => {
                self.walk_stmt(&for_c.init, env);
                self.walk_expr(&for_c.condition, env);
                self.walk_stmt(&for_c.step, env);
                let inner = env.clone();
                self.walk_block(&for_c.body, inner);
            }
            StmtKind::While { condition, body } => {
                self.walk_expr(condition, env);
                let mut inner = env.clone();
                refine_condition(condition, &mut inner, true);
                self.walk_block(body, inner);
            }
            StmtKind::Loop(body) => self.walk_block(body, env.clone()),
        }
    }

    fn walk_expr(&mut self, expr: &Expr, env: &mut Env) {
        match &expr.kind {
            ExprKind::Call { callee, args } => {
                self.walk_expr(callee, env);
                let mut values = Vec::new();
                for arg in args {
                    self.walk_expr(arg, env);
                    values.push((arg, interval::eval_expr(arg, env)));
                }
                self.check_call(expr, callee, &values, env);
            }
            ExprKind::Binary { left, right, .. } => {
                self.walk_expr(left, env);
                self.walk_expr(right, env);
            }
            ExprKind::Unary { operand, .. }
            | ExprKind::Member {
                object: operand, ..
            } => {
                self.walk_expr(operand, env);
            }
            ExprKind::Index { object, index } => {
                self.walk_expr(object, env);
                self.walk_expr(index, env);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.walk_expr(element, env);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.walk_expr(element, env),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.walk_expr(&field.value, env);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.walk_expr(condition, env);
                let mut then_env = env.clone();
                refine_condition(condition, &mut then_env, true);
                self.walk_block(then_branch, then_env);
                if let Some(branch) = else_branch {
                    let mut else_env = env.clone();
                    refine_condition(condition, &mut else_env, false);
                    self.walk_expr(branch, &mut else_env);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.walk_expr(scrutinee, env);
                for arm in arms {
                    let mut arm_env = env.clone();
                    if let Some(guard) = &arm.guard {
                        self.walk_expr(guard, &mut arm_env);
                    }
                    self.walk_expr(&arm.body, &mut arm_env);
                }
            }
            ExprKind::Block(block) => self.walk_block(block, env.clone()),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.walk_expr(start, env);
                }
                if let Some(end) = end {
                    self.walk_expr(end, env);
                }
            }
            ExprKind::Assign { target, op, value } => {
                self.walk_expr(target, env);
                self.walk_expr(value, env);
                if let ExprKind::Identifier(name) = &target.kind {
                    let domain = super::super::domain::add_interval;
                    let updated = match op {
                        AssignOp::Assign => interval::eval_expr(value, env),
                        AssignOp::AddAssign => interval::eval_expr(value, env)
                            .and_then(|v| env.get(name).and_then(|c| domain(c, &v))),
                        AssignOp::SubtractAssign => interval::eval_expr(value, env).and_then(|v| {
                            env.get(name)
                                .and_then(|c| super::super::domain::sub_interval(c, &v))
                        }),
                        _ => None,
                    };
                    if let Some(updated) = updated {
                        env.insert(name.clone(), updated);
                    }
                }
            }
            ExprKind::Return(Some(value)) => self.walk_expr(value, env),
            ExprKind::Try(inner) | ExprKind::Paren(inner) => self.walk_expr(inner, env),
            ExprKind::Cast { operand, .. } => self.walk_expr(operand, env),
            _ => {}
        }
    }

    fn check_call(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        args: &[(&Expr, Option<super::super::domain::Interval>)],
        caller_env: &Env,
    ) {
        let Some((id, DefKind::Function)) = self.ctx.call_target(callee) else {
            return;
        };
        let Some(function) = self.ctx.function_by_id(id) else {
            return;
        };
        let requires: Vec<&ContractClause> = function
            .clauses
            .iter()
            .filter(|clause| clause.kind == ContractKind::Requires)
            .collect();
        if requires.is_empty() {
            return;
        }
        let mut env: Env = BTreeMap::new();
        for (position, param) in function.params.iter().enumerate() {
            let value = args
                .get(position)
                .and_then(|(_, value)| value.clone())
                .or_else(|| {
                    args.get(position)
                        .and_then(|(arg, _)| interval::eval_expr(arg, caller_env))
                });
            if let Some(value) = value {
                env.insert(param.name.clone(), value);
            }
        }
        for clause in requires {
            if interval::eval_bool(&clause.expr, &env) == Some(true) {
                continue;
            }
            let name = self
                .ctx
                .resolution
                .def(id)
                .map_or_else(|| "callee".to_owned(), |def| def.name().to_owned());
            self.ctx.report(
                self.out,
                "E0512",
                format!("precondition `requires` of `{name}` is not provably true at this call"),
                expr.span,
                "guard the call so the precondition follows from the argument ranges",
            );
        }
    }
}
