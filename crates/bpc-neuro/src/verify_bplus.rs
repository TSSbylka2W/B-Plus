use crate::verify_pool_types::{VerifyDiagnostic, diagnostic_item};
use bpc_diagnostics::Diagnostic;

fn convert(items: Vec<Diagnostic>, source_len: u32, default_syntax: bool) -> Vec<VerifyDiagnostic> {
    items
        .into_iter()
        .take(64)
        .map(|item| {
            let syntax = default_syntax;
            let (start, end) = item
                .span()
                .map_or((0, source_len), |span| (span.start(), span.end()));
            diagnostic_item(item.id(), item.message(), start, end, syntax)
        })
        .collect()
}

fn strict_diagnostics(
    program: &bpc_parser::ast::Program,
    resolution: &bpc_resolver::Resolution,
    checked: &bpc_typecheck::CheckedProgram,
    file: &str,
    source: &str,
) -> Vec<VerifyDiagnostic> {
    let len = u32::try_from(source.len()).unwrap_or(u32::MAX);
    if let Err(error) = bpc_strict::check_strict(program, resolution, checked, file) {
        return convert(error.into_diagnostics(), len, false);
    }
    let hard =
        bpc_strict::check_hard_style_with_source(program, resolution, checked, file, source);
    convert(hard, len, false)
}

pub fn verify_bplus(file: &str, source: &str) -> Vec<VerifyDiagnostic> {
    let len = u32::try_from(source.len()).unwrap_or(u32::MAX);
    let program = match bpc_parser::parse_program(source, file) {
        Ok(program) => program,
        Err(error) => return convert(error.into_diagnostics(), len, true),
    };
    let resolution = match bpc_resolver::resolve_program(&program, file) {
        Ok(resolution) => resolution,
        Err(error) => return convert(error.into_diagnostics(), len, true),
    };
    let checked = match bpc_typecheck::check_program(&program, &resolution, file) {
        Ok(checked) => checked,
        Err(error) => return convert(error.into_diagnostics(), len, false),
    };
    strict_diagnostics(&program, &resolution, &checked, file, source)
}
