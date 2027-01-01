mod contracts;
mod contracts_walk;
mod contracts_walker;
mod decreases;
mod decreases_infer;
mod decreases_linear;
mod decreases_scan;
mod effects;
mod effects_builtins;
mod effects_guard;
mod helpers;
mod interval;
mod match_check;
mod must_use;
mod unsafe_check;
pub(super) mod walk;

use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use bpc_parser::ast::{FunctionItem, ItemKind, Program};
use bpc_resolver::{DefId, DefKind, Resolution};
use bpc_typecheck::{CheckedProgram, Ty};

pub(super) fn apply_requires(
    rules: &super::Rules<'_>,
    function: &FunctionItem,
    item_span: ByteSpan,
    state: &mut super::domain::State,
) {
    contracts::apply_requires(rules, function, item_span, state);
}

pub(super) fn check_ensures(
    rules: &mut super::Rules<'_>,
    clauses: &[bpc_parser::ast::ContractClause],
    params: &[(String, DefId)],
    result: Option<&super::domain::Interval>,
    state: &super::domain::State,
    span: ByteSpan,
) {
    contracts::check_ensures(rules, clauses, params, result, state, span);
}

pub(super) struct Context<'a> {
    pub program: &'a Program,
    pub resolution: &'a Resolution,
    pub checked: &'a CheckedProgram,
    pub file: &'a str,
}

impl<'a> Context<'a> {
    fn function_by_id(&self, id: DefId) -> Option<&'a FunctionItem> {
        let name = self.resolution.def(id)?.name();
        self.program
            .items()
            .iter()
            .find_map(|item| match &item.kind {
                ItemKind::Function(function) if function.name == name => Some(function),
                _ => None,
            })
    }

    pub fn builtin_name(&self, callee: &bpc_parser::ast::Expr) -> Option<&'a str> {
        let id = self.resolution.references().iter().find_map(|reference| {
            (reference.span() == callee.span).then_some(reference.target())
        })?;
        let def = self.resolution.def(id)?;
        (def.kind() == DefKind::BuiltinFunction).then(|| def.name())
    }

    pub fn call_target(&self, callee: &bpc_parser::ast::Expr) -> Option<(DefId, DefKind)> {
        let id = self.resolution.references().iter().find_map(|reference| {
            (reference.span() == callee.span).then_some(reference.target())
        })?;
        let def = self.resolution.def(id)?;
        Some((id, def.kind()))
    }

    pub fn expr_ty(&self, expr: &bpc_parser::ast::Expr) -> Ty {
        self.checked.ty_of_expr(expr).cloned().unwrap_or(Ty::Any)
    }

    pub fn report(
        &self,
        out: &mut Vec<Diagnostic>,
        code: &str,
        message: String,
        span: ByteSpan,
        help: &str,
    ) {
        if let Ok(diagnostic) = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message)
        {
            out.push(
                diagnostic
                    .with_file(self.file.to_owned())
                    .with_span(span)
                    .with_help(help),
            );
        }
    }
}

pub(super) fn extended_diagnostics(
    program: &Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
) -> Vec<Diagnostic> {
    let context = Context {
        program,
        resolution,
        checked,
        file,
    };
    let mut out = Vec::new();
    match_check::check_program(&context, &mut out);
    contracts_walk::check_program(&context, &mut out);
    decreases::check_program(&context, &mut out);
    effects::check_program(&context, &mut out);
    must_use::check_program(&context, &mut out);
    super::thread_data::check(&context, &mut out);
    if program.forbid_unsafe() {
        unsafe_check::check_program(&context, &mut out);
    }
    out
}

pub(super) fn attribute_present(attributes: &[bpc_parser::ast::Attribute], name: &str) -> bool {
    attributes.iter().any(|attribute| attribute.name == name)
}

pub(super) fn type_is_result_like(ty: &Ty, resolution: &Resolution) -> bool {
    let Ty::Named(id) = ty else {
        return false;
    };
    resolution.def(*id).is_some_and(|def| {
        let base = def
            .name()
            .split_once("__")
            .map_or_else(|| def.name(), |(base, _)| base);
        let base = base.split_once('<').map_or(base, |(base, _)| base);
        def.kind().is_type() && matches!(base, "Result" | "Option")
    })
}
