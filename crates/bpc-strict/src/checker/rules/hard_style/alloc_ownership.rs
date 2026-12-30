use super::alloc_ownership_analysis::Analysis;
use super::alloc_ownership_live::{Live, report_leaks};
use super::{Context, each_function};
use bpc_diagnostics::Diagnostic;

pub(super) fn check(ctx: &Context<'_>, out: &mut Vec<Diagnostic>) {
    each_function(ctx.program, &mut |function, _| {
        if function
            .attributes
            .iter()
            .any(|attribute| attribute.name == "init_alloc")
        {
            return;
        }
        let mut analysis = Analysis { ctx, out };
        if let Some(mut live) = analysis.block(&function.body, Live::default()) {
            report_leaks(ctx, out, &mut live);
        }
    });
}
