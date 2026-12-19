use super::helpers::{identifier_name, parse_int, pattern_variant_name};
use super::walk::{self, pattern_is_wildcard};
use super::{Context, attribute_present};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    Block, EnumItem, Expr, ExprKind, ItemKind, Literal, MatchArm, Pattern, Stmt, StmtKind,
};
use bpc_typecheck::Ty;
use std::collections::{BTreeMap, BTreeSet};
mod domain {
    pub use super::super::super::domain::*;
}

struct Checker<'a, 'b> {
    ctx: &'a Context<'b>,
    out: &'a mut Vec<bpc_diagnostics::Diagnostic>,
    reported: BTreeSet<u32>,
}

pub(super) fn check_program(ctx: &Context<'_>, out: &mut Vec<bpc_diagnostics::Diagnostic>) {
    let mut checker = Checker {
        ctx,
        out,
        reported: BTreeSet::new(),
    };
    for item in ctx.program.items() {
        match &item.kind {
            ItemKind::Function(function) => {
                if attribute_present(&function.attributes, "allow_incomplete") {
                    continue;
                }
                let env = function_env(function);
                checker.check_block(&function.body, &env);
            }
            ItemKind::Entry(entry) => checker.check_block(&entry.body, &BTreeMap::new()),
            ItemKind::State(state) => {
                for member in &state.members {
                    match member {
                        bpc_parser::ast::StateMember::Entry(block)
                        | bpc_parser::ast::StateMember::Exit(block) => {
                            checker.check_block(block, &BTreeMap::new());
                        }
                        bpc_parser::ast::StateMember::Transition(transition) => {
                            if let Some(guard) = &transition.guard {
                                checker.check_expr(guard, &BTreeMap::new());
                            }
                            if let Some(body) = &transition.body {
                                checker.check_block(body, &BTreeMap::new());
                            }
                        }
                        bpc_parser::ast::StateMember::Var(statement) => {
                            checker.check_stmt(statement, &mut BTreeMap::new());
                        }
                    }
                }
            }
            ItemKind::Pipeline(pipeline) => {
                for resource in &pipeline.resources {
                    for statement in &resource.statements {
                        checker.check_stmt(statement, &mut BTreeMap::new());
                    }
                }
                for pass in &pipeline.passes {
                    for statement in &pass.statements {
                        checker.check_stmt(statement, &mut BTreeMap::new());
                    }
                }
            }
            ItemKind::Global(statement) => checker.check_stmt(statement, &mut BTreeMap::new()),
            ItemKind::Fire(fire) => {
                for arg in &fire.args {
                    checker.check_expr(arg, &BTreeMap::new());
                }
            }
            ItemKind::Struct(_)
            | ItemKind::Enum(_)
            | ItemKind::Import(_)
            | ItemKind::Trait(_)
            | ItemKind::Impl(_) => {}
        }
    }
}

fn function_env(function: &bpc_parser::ast::FunctionItem) -> BTreeMap<String, domain::Interval> {
    let mut env = BTreeMap::new();
    for param in &function.params {
        if let Some(interval) = super::interval::interval_of_type(&param.ty) {
            env.insert(param.name.clone(), interval);
        }
    }
    env
}

impl Checker<'_, '_> {
    fn check_block(&mut self, block: &Block, env: &BTreeMap<String, domain::Interval>) {
        let mut env = env.clone();
        for statement in &block.statements {
            self.check_stmt(statement, &mut env);
        }
    }

    fn check_stmt(&mut self, statement: &Stmt, env: &mut BTreeMap<String, domain::Interval>) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    self.check_expr(init, env);
                    if let Some(ty) = &let_stmt.ty {
                        if let Some(interval) = super::interval::interval_of_type(ty) {
                            env.insert(let_stmt.name.clone(), interval);
                        }
                    } else if let Some(interval) = super::interval::eval_expr(init, env) {
                        env.insert(let_stmt.name.clone(), interval);
                    }
                } else if let Some(ty) = &let_stmt.ty
                    && let Some(interval) = super::interval::interval_of_type(ty)
                {
                    env.insert(let_stmt.name.clone(), interval);
                }
            }
            StmtKind::Expr(expr) => self.check_expr(expr, env),
            StmtKind::ForRange(for_range) => {
                self.check_expr(&for_range.start, env);
                self.check_expr(&for_range.end, env);
                let mut inner = env.clone();
                if let (Some(start), Some(end)) = (
                    super::interval::eval_expr(&for_range.start, env),
                    super::interval::eval_expr(&for_range.end, env),
                ) {
                    let hi = end.const_hi().map_or(domain::Bound::PosInf, |value| {
                        domain::Bound::Const(if for_range.inclusive {
                            value
                        } else {
                            value - 1
                        })
                    });
                    inner.insert(
                        for_range.name.clone(),
                        domain::Interval { lo: start.lo, hi },
                    );
                }
                self.check_block(&for_range.body, &inner);
            }
            StmtKind::ForC(for_c) => {
                self.check_stmt(&for_c.init, env);
                self.check_expr(&for_c.condition, env);
                self.check_stmt(&for_c.step, env);
                self.check_block(&for_c.body, env);
            }
            StmtKind::While { condition, body } => {
                self.check_expr(condition, env);
                self.check_block(body, env);
            }
            StmtKind::Loop(body) => self.check_block(body, env),
        }
    }

    fn check_expr(&mut self, expr: &Expr, env: &BTreeMap<String, domain::Interval>) {
        let mut matches = Vec::new();
        walk::visit_expr(expr, &mut |node| {
            if let ExprKind::Match { scrutinee, arms } = &node.kind {
                matches.push((node.span, scrutinee.as_ref().clone(), arms.clone()));
            }
        });
        for (span, scrutinee, arms) in matches {
            self.check_match(span, &scrutinee, &arms, env);
        }
    }

    fn check_match(
        &mut self,
        span: ByteSpan,
        scrutinee: &Expr,
        arms: &[MatchArm],
        env: &BTreeMap<String, domain::Interval>,
    ) {
        if !self.reported.insert(span.start()) {
            return;
        }
        let has_wildcard = arms
            .iter()
            .any(|arm| arm.guard.is_none() && pattern_is_wildcard(&arm.pattern));
        let ty = self.ctx.expr_ty(scrutinee);
        if has_wildcard && !arms.is_empty() {
            return;
        }
        match ty {
            Ty::Bool => {
                let mut covered = BTreeSet::new();
                for arm in arms.iter().filter(|arm| arm.guard.is_none()) {
                    if let Pattern::Literal(Literal::Bool(value)) = &arm.pattern {
                        covered.insert(*value);
                    }
                }
                if !covered.contains(&true) {
                    self.report(span, "`true`");
                } else if !covered.contains(&false) {
                    self.report(span, "`false`");
                }
            }
            Ty::Named(def_id) => {
                let variants = self.variant_names(def_id);
                let mut covered = BTreeSet::new();
                for arm in arms.iter().filter(|arm| arm.guard.is_none()) {
                    if let Some(name) = pattern_variant_name(&arm.pattern) {
                        covered.insert(name.to_owned());
                    }
                }
                for variant in variants {
                    if !covered.contains(&variant) {
                        self.report(span, &format!("`{variant}(_)`"));
                        return;
                    }
                }
            }
            Ty::Int(_) => {
                let mut covered = BTreeSet::new();
                for arm in arms.iter().filter(|arm| arm.guard.is_none()) {
                    if let Pattern::Literal(Literal::Int(text)) = &arm.pattern
                        && let Some(value) = parse_int(text)
                    {
                        covered.insert(value);
                    }
                }
                let interval = env
                    .get(&identifier_name(scrutinee))
                    .cloned()
                    .or_else(|| super::interval::eval_expr(scrutinee, env));
                if let Some(interval) = interval
                    && let (Some(lo), Some(hi)) = (interval.const_lo(), interval.const_hi())
                    && hi >= lo
                    && hi.saturating_sub(lo) <= 4096
                {
                    for value in lo..=hi {
                        if !covered.contains(&value) {
                            self.report(span, &format!("`{value}`"));
                            return;
                        }
                    }
                } else {
                    self.report(span, "`_`");
                }
            }
            _ => {
                if arms.is_empty() || !has_wildcard {
                    self.report(span, "`_`");
                }
            }
        }
    }

    fn variant_names(&self, def_id: bpc_resolver::DefId) -> Vec<String> {
        let mut names: Vec<String> = self
            .ctx
            .resolution
            .variants_of(def_id)
            .map(|variant| variant.name().to_owned())
            .collect();
        if names.is_empty()
            && let Some(name) = self.ctx.resolution.def(def_id).map(bpc_resolver::Def::name)
        {
            for item in self.ctx.program.items() {
                if let ItemKind::Enum(EnumItem {
                    name: enum_name,
                    variants,
                    ..
                }) = &item.kind
                    && enum_name == name
                {
                    names = variants
                        .iter()
                        .map(|variant| variant.name.clone())
                        .collect();
                }
            }
        }
        names
    }

    fn report(&mut self, span: ByteSpan, missing: &str) {
        let message = format!("non-exhaustive match: missing pattern: {missing}");
        self.ctx.report(
            self.out,
            "E0510",
            message,
            span,
            "add the missing arm or a wildcard `_` arm",
        );
    }
}
