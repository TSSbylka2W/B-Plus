mod alloc_ownership_analysis;
mod alloc_ownership_live;
mod csprng_guard_helpers;
mod duplicate_branch_same;
mod hygiene_constants_usage;
mod hygiene_div_consts;
mod hygiene_div_guard;
mod hygiene_loops_consts;
mod hygiene_loops_mutation;
mod loop_invariant_invariant;
mod numeric_parse_scan;
mod shift_ops_facts;
mod address_compare;
mod align;
mod alloc;
mod alloc_ownership;
mod bloat;
mod calls;
mod casts;
mod checked_intrinsic;
mod complexity;
mod const_names;
mod copy_bloat;
mod copy_paste;
mod copy_paste_hash;
mod csprng_guard;
mod delimiter_concat;
mod duplicate_branch;
mod empty_branch;
mod hardcode;
mod hygiene_buffers;
mod hygiene_constants;
mod hygiene_div;
mod hygiene_errors;
mod hygiene_fake_use;
mod hygiene_loop_alloc;
mod hygiene_loops;
mod hygiene_names;
mod hygiene_params;
mod hygiene_size;
mod hygiene_strings;
mod hygiene_tests;
mod hygiene_unchecked;
mod hygiene_whitespace;
mod immutability;
mod layout;
mod loop_invariant;
mod loop_tail_guard;
mod magic;
mod mmio_access;
mod net_eof;
mod network_addr;
mod network_buffers;
mod network_idle;
mod network_loops;
mod non_ascii;
mod numeric_parse;
mod ptr_len_ctor;
mod returns;
mod shift_ops;
mod specialization;
mod struct_repeat;
mod stubs;
mod taint_deps;
mod taint_params;
mod tautological_bound;
mod tests;
mod trailing_semicolon;
mod validator_dedup;
mod zero_read_error;

use super::extended::Context;
use bpc_diagnostics::{ByteSpan, Diagnostic, Edit, Fix, FixSafety, Severity, Stage};
use bpc_resolver::Resolution;
use bpc_typecheck::CheckedProgram;

fn root_program(program: &bpc_parser::ast::Program) -> bpc_parser::ast::Program {
    let Some(root) = program.source_files().first() else {
        return program.clone();
    };
    let items = program
        .items()
        .iter()
        .filter(|item| item.span.start() >= root.start && item.span.end() <= root.end)
        .cloned()
        .collect();
    let mut filtered = bpc_parser::ast::Program::new(items)
        .with_tests(program.tests().to_vec())
        .with_source_files(program.source_files().to_vec());
    if program.forbid_unsafe() {
        filtered = filtered.with_forbid_unsafe(true);
    }
    filtered
}

pub fn check_hard_style(
    program: &bpc_parser::ast::Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
) -> Vec<Diagnostic> {
    let program = &root_program(program);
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
    duplicate_branch::check(&ctx, &mut out);
    empty_branch::check(&ctx, &mut out);
    magic::check(&ctx, &mut out);
    const_names::check(&ctx, &mut out);
    taint_params::check(&ctx, &mut out);
    copy_bloat::check(&ctx, &mut out);
    layout::check(&ctx, &mut out);
    immutability::check(&ctx, &mut out);
    hygiene_names::check(&ctx, &mut out);
    hygiene_constants::check(&ctx, &mut out);
    hygiene_fake_use::check(&ctx, &mut out);
    hygiene_size::check(&ctx, &mut out);
    hygiene_loops::check(&ctx, &mut out);
    hygiene_params::check(&ctx, &mut out);
    hygiene_strings::check(&ctx, &mut out);
    hygiene_loop_alloc::check(&ctx, &mut out);
    hygiene_errors::check(&ctx, &mut out);
    hygiene_div::check(&ctx, &mut out);
    hygiene_tests::check(&ctx, &mut out);
    hygiene_buffers::check(&ctx, &mut out);
    hygiene_unchecked::check(&ctx, &mut out);
    checked_intrinsic::check(&ctx, &mut out);
    loop_tail_guard::check(&ctx, &mut out);
    loop_invariant::check(&ctx, &mut out);
    network_loops::check(&ctx, &mut out);
    network_idle::check(&ctx, &mut out);
    network_addr::check(&ctx, &mut out);
    network_buffers::check(&ctx, &mut out);
    net_eof::check(&ctx, &mut out);
    address_compare::check(&ctx, &mut out);
    shift_ops::check(&ctx, &mut out);
    struct_repeat::check(&ctx, &mut out);
    validator_dedup::check(&ctx, &mut out);
    numeric_parse::check(&ctx, &mut out);
    csprng_guard::check(&ctx, &mut out);
    alloc_ownership::check(&ctx, &mut out);
    delimiter_concat::check(&ctx, &mut out);
    specialization::check(&ctx, &mut out);
    ptr_len_ctor::check(&ctx, &mut out);
    mmio_access::check(&ctx, &mut out);
    tautological_bound::check(&ctx, &mut out);
    zero_read_error::check(&ctx, &mut out);
    super::thread_data::check(&ctx, &mut out);
    out
}

pub fn check_hard_style_with_source(
    program: &bpc_parser::ast::Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    file: &str,
    source: &str,
) -> Vec<Diagnostic> {
    let mut out = check_hard_style(program, resolution, checked, file);
    out.extend(hygiene_whitespace::check_source(source, file));
    out.extend(non_ascii::check_source(source, file));
    out.extend(trailing_semicolon::check_source(source, file));
    out
}

pub fn check_hard_style_syntax(program: &bpc_parser::ast::Program, file: &str) -> Vec<Diagnostic> {
    let program = &root_program(program);
    let mut out = empty_branch::check_program(program, file);
    out.extend(duplicate_branch::check_program(program, file));
    out
}

pub fn check_hard_style_syntax_with_source(
    program: &bpc_parser::ast::Program,
    file: &str,
    source: &str,
) -> Vec<Diagnostic> {
    let mut out = check_hard_style_syntax(program, file);
    out.extend(hygiene_whitespace::check_source(source, file));
    out.extend(non_ascii::check_source(source, file));
    out.extend(trailing_semicolon::check_source(source, file));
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
mod mod_ext1;
pub use self::mod_ext1::*;
