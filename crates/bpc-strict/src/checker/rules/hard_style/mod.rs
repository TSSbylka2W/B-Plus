mod align;
mod alloc;
mod calls;
mod hardcode;
mod returns;
mod stubs;
mod tests;

use super::extended::Context;
use bpc_diagnostics::{ByteSpan, Diagnostic, Edit, Fix, FixSafety, Severity, Stage};
use bpc_resolver::Resolution;
use bpc_typecheck::CheckedProgram;

pub fn check_hard_style(
    program: &bpc_parser::ast::Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
) -> Vec<Diagnostic> {
    if program.allow_legacy_style() {
        return Vec::new();
    }
    let ctx = Context {
        program,
        resolution,
        checked,
        file,
    };
    let mut out = Vec::new();
    alloc::check(&ctx, &mut out);
    align::check(&ctx, &mut out);
    calls::check(&ctx, &mut out);
    returns::check(&ctx, &mut out);
    tests::check(&ctx, &mut out);
    stubs::check(&ctx, &mut out);
    hardcode::check(&ctx, &mut out);
    out
}

pub(super) fn push(
    ctx: &Context<'_>,
    out: &mut Vec<Diagnostic>,
    code: &str,
    message: String,
    span: ByteSpan,
    help: &str,
) {
    if let Ok(diagnostic) = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message) {
        out.push(
            diagnostic
                .with_file(ctx.file.to_owned())
                .with_span(span)
                .with_help(help),
        );
    }
}

pub(super) fn push_with_fix(
    ctx: &Context<'_>,
    out: &mut Vec<Diagnostic>,
    code: &str,
    message: String,
    span: ByteSpan,
    help: &str,
    title: &str,
    replacement: &str,
) {
    let fix = Edit::try_new(span.start(), span.end(), replacement)
        .ok()
        .and_then(|edit| Fix::try_new(title, FixSafety::Unsafe, vec![edit]).ok());
    if let Ok(diagnostic) = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message) {
        let mut diagnostic = diagnostic
            .with_file(ctx.file.to_owned())
            .with_span(span)
            .with_help(help);
        if let Some(fix) = fix {
            diagnostic = diagnostic.with_fix(fix);
        }
        out.push(diagnostic);
    }
}

pub(super) fn push_insert_fix(
    ctx: &Context<'_>,
    out: &mut Vec<Diagnostic>,
    code: &str,
    message: String,
    span: ByteSpan,
    help: &str,
    title: &str,
    insertion: &str,
    at: u32,
) {
    let fix = Edit::try_new(at, at, insertion)
        .ok()
        .and_then(|edit| Fix::try_new(title, FixSafety::Safe, vec![edit]).ok());
    if let Ok(diagnostic) = Diagnostic::try_new(code, Severity::Error, Stage::Frontend, message) {
        let mut diagnostic = diagnostic
            .with_file(ctx.file.to_owned())
            .with_span(span)
            .with_help(help);
        if let Some(fix) = fix {
            diagnostic = diagnostic.with_fix(fix);
        }
        out.push(diagnostic);
    }
}

pub(super) fn is_hot(function: &bpc_parser::ast::FunctionItem) -> bool {
    function
        .attributes
        .iter()
        .any(|attribute| attribute.name == "hot_path")
}

pub(super) fn is_gpu(function: &bpc_parser::ast::FunctionItem) -> bool {
    function
        .attributes
        .iter()
        .any(|attribute| attribute.name == "gpu")
}
