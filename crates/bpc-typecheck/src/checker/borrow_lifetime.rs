use super::Checker;
use bpc_parser::ast::Expr;
use std::collections::BTreeSet;

impl Checker<'_> {
    pub(crate) fn check_return_origins(&mut self, value: Option<&Expr>) {
        let Some(expr) = value else {
            return;
        };
        let origins = self.expr_origins(expr.span);
        for origin in origins {
            let info = self.borrow.vars.get(&origin.root).cloned();
            if let Some(info) = info
                && !info.is_global
            {
                self.error(
                    "E0334",
                    format!(
                        "cannot return a reference, pointer, or slice to local variable `{}`",
                        info.name
                    ),
                    expr.span,
                    "return an owned value or a borrow with a longer lifetime",
                );
            }
        }
    }

    pub(crate) fn check_block_result_escape(&mut self, last_expr: Option<&Expr>) {
        let Some(expr) = last_expr else {
            return;
        };
        let origins = self.expr_origins(expr.span);
        if origins.is_empty() {
            return;
        }
        let in_scope: BTreeSet<u32> = self
            .borrow_scopes
            .last()
            .map_or_default(|scope| scope.iter().copied().collect());
        for origin in origins {
            if !in_scope.contains(&origin.root) {
                continue;
            }
            let name = self
                .borrow
                .vars
                .get(&origin.root)
                .map_or_default(|info| info.name.clone());
            self.error(
                "E0334",
                format!("reference to `{name}` does not live long enough"),
                expr.span,
                "do not return a reference to a variable declared in this block",
            );
        }
    }

    pub(crate) fn check_scope_end(&mut self, popped: &[u32]) {
        if popped.is_empty() {
            return;
        }
        let popped_set: BTreeSet<u32> = popped.iter().copied().collect();
        let mut errors = Vec::new();
        for scope in &self.env {
            for binding in scope.values() {
                for origin in &binding.origins {
                    if popped_set.contains(&origin.root)
                        && let Some(info) = self.borrow.vars.get(&binding.id)
                    {
                        let owner = self
                            .borrow
                            .vars
                            .get(&origin.root)
                            .map_or_default(|info| info.name.clone());
                        errors.push((info.name.clone(), owner, info.span));
                    }
                }
            }
        }
        for (holder, owner, span) in errors {
            self.error(
                "E0334",
                format!("reference `{holder}` would outlive borrowed variable `{owner}`"),
                span,
                "keep the borrow within the lifetime of the borrowed variable",
            );
        }
    }
}
