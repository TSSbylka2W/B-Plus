mod align;
mod alloc;
mod bloat;
mod calls;
mod casts;
mod complexity;
mod copy_bloat;
mod copy_paste;
mod copy_paste_hash;
mod empty_branch;
mod hardcode;
mod immutability;
mod layout;
mod magic;
mod returns;
mod stubs;
mod taint_deps;
mod taint_params;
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
    bloat::check(&ctx, &mut out);
    casts::check(&ctx, &mut out);
    complexity::check(&ctx, &mut out);
    copy_paste::check(&ctx, &mut out);
    empty_branch::check(&ctx, &mut out);
    magic::check(&ctx, &mut out);
    taint_params::check(&ctx, &mut out);
    copy_bloat::check(&ctx, &mut out);
    layout::check(&ctx, &mut out);
    immutability::check(&ctx, &mut out);
    out
}

pub fn check_hard_style_syntax(program: &bpc_parser::ast::Program, file: &str) -> Vec<Diagnostic> {
    empty_branch::check_program(program, file)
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
    fix: (&str, &str),
) {
    let (title, replacement) = fix;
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
    fix: (&str, &str, u32),
) {
    let (title, insertion, at) = fix;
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
