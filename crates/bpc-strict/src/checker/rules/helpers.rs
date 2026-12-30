use super::Rules;
use super::domain::{self, State};
use super::expr::{ResourceRef, Value};
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use bpc_parser::ast::{Expr, ExprKind, UnaryOp};
use bpc_resolver::{DefId, DefKind};
use bpc_typecheck::{IntKind, Ty};

impl Rules<'_> {
    pub fn def_name(&self, id: DefId) -> String {
        self.resolution.def(id).map_or_else(
            || format!("value_{}", id.index()),
            |def| def.name().to_owned(),
        )
    }

    pub fn def_span(&self, id: DefId) -> ByteSpan {
        self.resolution
            .def(id)
            .map_or(ByteSpan::saturating_new(0, 0), |def| def.span())
    }

    pub fn def_kind(&self, id: DefId) -> Option<DefKind> {
        self.resolution.def(id).map(|def| def.kind())
    }

    pub fn is_global(&self, id: DefId) -> bool {
        self.index.globals.contains(&id)
    }

    pub fn var_def(&self, expr: &Expr) -> Option<DefId> {
        let ExprKind::Identifier(_) = &expr.kind else {
            return None;
        };
        let id = self.index.ref_at(expr.span)?;
        matches!(
            self.def_kind(id),
            Some(
                DefKind::Local
                    | DefKind::Parameter
                    | DefKind::Global
                    | DefKind::Const
                    | DefKind::StateVariable,
            )
        )
        .then_some(id)
    }

    pub fn var_def_peeled(&self, expr: &Expr) -> Option<DefId> {
        match &expr.kind {
            ExprKind::Paren(inner) => self.var_def_peeled(inner),
            _ => self.var_def(expr),
        }
    }

    pub fn expr_ty(&self, expr: &Expr) -> Ty {
        self.checked.ty_of_expr(expr).cloned().unwrap_or(Ty::Any)
    }

    pub fn int_ty(&self, expr: &Expr) -> Ty {
        match self.expr_ty(expr) {
            Ty::Int(_) => self.expr_ty(expr),
            _ => Ty::Int(IntKind::I64),
        }
    }

    pub fn pointer_rooted_place(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => {
                self.pointer_rooted_place(object)
            }
            ExprKind::Unary {
                op: UnaryOp::Dereference,
                ..
            } => true,
            ExprKind::Paren(inner) => self.pointer_rooted_place(inner),
            _ => matches!(self.expr_ty(expr), Ty::Ptr(_)),
        }
    }

    pub fn report(&mut self, code: &str, message: String, span: ByteSpan, help: &str) {
        let key = (code.to_owned(), span.start());
        if !self.reported.insert(key) {
            return;
        }
        if let Ok(diagnostic) = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message)
        {
            self.errors.push(
                diagnostic
                    .with_file(self.file.clone())
                    .with_span(span)
                    .with_help(help),
            );
        }
    }

    pub fn report_leak(&mut self, var: DefId, kind: domain::ResourceKind, span: ByteSpan) {
        let code = if kind == domain::ResourceKind::Task {
            "E0420"
        } else {
            "E0413"
        };
        let key = (format!("{code}#{}", var.index()), 0);
        if !self.reported.insert(key) {
            return;
        }
        let name = self.def_name(var);
        let action = match kind {
            domain::ResourceKind::File => Some("file_close"),
            domain::ResourceKind::Socket => Some("net_close"),
            domain::ResourceKind::Memory => Some("mem_free"),
            domain::ResourceKind::Task => Some("thread_join"),
            domain::ResourceKind::Unknown => None,
        };
        let owner_span = self.def_span(var);
        let _ = span;
        let message = if code == "E0420" {
            format!("child task `{name}` is not joined before its scope exits")
        } else {
            format!("resource `{name}` is not released on every path")
        };
        let help = action.map_or_else(
            || {
                "release the resource with its matching release function or transfer ownership"
                    .to_owned()
            },
            |action| format!("call `{action}` on every path or transfer ownership"),
        );
        self.report(code, message, owner_span, &help);
    }

    pub fn consume_value(&mut self, value: &Value, state: &State, span: ByteSpan) {
        self.consume_value_allowing_resource(value, state, span, false);
    }

    pub fn consume_value_allowing_resource(
        &mut self,
        value: &Value,
        state: &State,
        span: ByteSpan,
        allow_resource: bool,
    ) {
        if let Some(kind) = value.unchecked {
            let detail = match kind {
                domain::CheckKind::Status => "negative error status",
                domain::CheckKind::AllocZero => "null allocation result",
            };
            self.report(
                "E0416",
                format!("unchecked {detail} is used without validation"),
                span,
                "compare the result with a constant (for example `res >= 0`) first",
            );
        }
        if value.send.is_some() {
            self.report(
                "E0419",
                "network send result is discarded before completion is handled".to_owned(),
                span,
                "store the result and compare it with the full byte count",
            );
        }
        if !allow_resource && matches!(value.resource, Some(ResourceRef::Fresh(_))) {
            self.report(
                "E0429",
                "freshly acquired resource is discarded without release".to_owned(),
                span,
                "bind the resource to a variable and release it on every path",
            );
        }
        if let Some(ResourceRef::Owned(id)) = &value.resource {
            let _ = state;
            let _ = id;
        }
    }
}
