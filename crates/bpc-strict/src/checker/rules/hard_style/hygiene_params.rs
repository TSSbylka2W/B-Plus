use super::{Context, each_function, push};
use bpc_diagnostics::Diagnostic;
use bpc_parser::ast::TypeExpr;

const MAX_PARAMETERS: usize = 5;

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, span| {
        if function.params.len() > MAX_PARAMETERS {
            push(
                ctx,
                out,
                "E0550",
                format!(
                    "function `{}` has {} parameters (limit {MAX_PARAMETERS})",
                    function.name,
                    function.params.len()
                ),
                span,
                "group related arguments into a domain config struct passed by reference",
            );
        }
        if function.params.len() <= 1 {
            return;
        }
        for param in &function.params {
            if !matches!(&param.ty, TypeExpr::Named(name) if name == "bool") {
                continue;
            }
            push(
                ctx,
                out,
                "E0547",
                format!(
                    "function `{}` has boolean parameter `{}` in a multi-argument signature",
                    function.name, param.name
                ),
                span,
                "replace the bool flag with a named enum such as Mode::Enabled / Mode::Disabled",
            );
        }
    });
}
