use super::{Binding, Context, Env, ExprKind, LetStmt, Stmt, StmtKind, TypeExpr};
use crate::ast::{ForCStmt, ForRangeStmt, LetKeyword, Literal};
use std::collections::BTreeMap;

impl Context<'_> {
    pub(super) fn walk_let(
        &mut self,
        let_stmt: &mut LetStmt,
        statement_span: bpc_diagnostics::ByteSpan,
        env: &mut Env,
        prelude: &mut Vec<Stmt>,
    ) -> bool {
        let Some(init) = &mut let_stmt.init else {
            let ty = let_stmt
                .ty
                .clone()
                .unwrap_or_else(|| TypeExpr::Named("i64".to_owned()));
            if let Some(scope) = env.last_mut() {
                scope.insert(let_stmt.name.clone(), Binding::Value(ty));
            }
            return true;
        };
        if let ExprKind::Identifier(name) = &init.kind {
            let name = name.clone();
            if let Some(Binding::Closure(value)) = super::lookup(env, &name) {
                if let Some(scope) = env.last_mut() {
                    scope.insert(let_stmt.name.clone(), Binding::Closure(value));
                }
                return false;
            }
            if self.closures.contains_key(&name)
                && let Some(value) = self.capture_literal(&name, env, prelude, true)
            {
                if let Some(scope) = env.last_mut() {
                    scope.insert(let_stmt.name.clone(), Binding::Closure(value));
                }
                return false;
            }
        }
        self.walk_expr(init, env, prelude);
        let ty = let_stmt
            .ty
            .clone()
            .unwrap_or_else(|| self.infer_type(init, env));
        let _ = statement_span;
        if let Some(scope) = env.last_mut() {
            scope.insert(let_stmt.name.clone(), Binding::Value(ty));
        }
        true
    }

    pub(super) fn walk_for_range(
        &mut self,
        for_range: &mut ForRangeStmt,
        env: &mut Env,
        prelude: &mut Vec<Stmt>,
    ) {
        self.walk_expr(&mut for_range.start, env, prelude);
        self.walk_expr(&mut for_range.end, env, prelude);
        env.push(BTreeMap::new());
        if let Some(scope) = env.last_mut() {
            scope.insert(
                for_range.name.clone(),
                Binding::Value(TypeExpr::Named("i64".to_owned())),
            );
        }
        self.walk_scope(&mut for_range.body, env);
        env.pop();
    }

    pub(super) fn walk_for_c(
        &mut self,
        for_c: &mut ForCStmt,
        env: &mut Env,
        prelude: &mut Vec<Stmt>,
    ) {
        env.push(BTreeMap::new());
        let mut init_prelude = Vec::new();
        let init = self.walk_stmt((*for_c.init).clone(), env, &mut init_prelude);
        if let Some(statement) = init {
            *for_c.init = statement;
        } else {
            let noop_span = self.spans.span();
            let noop = LetStmt {
                keyword: LetKeyword::Let,
                keyword_span: noop_span,
                mutable: false,
                name: self.next_cap_name(),
                ty: Some(TypeExpr::Named("i64".to_owned())),
                init: Some(
                    self.spans
                        .expr(ExprKind::Literal(Literal::Int("0".to_owned()))),
                ),
            };
            *for_c.init = Stmt::new(StmtKind::Let(noop), noop_span);
        }
        prelude.append(&mut init_prelude);
        self.walk_expr(&mut for_c.condition, env, prelude);
        let mut step_prelude = Vec::new();
        if let Some(step) = self.walk_stmt((*for_c.step).clone(), env, &mut step_prelude) {
            *for_c.step = step;
        }
        self.walk_scope(&mut for_c.body, env);
        env.pop();
    }
}
