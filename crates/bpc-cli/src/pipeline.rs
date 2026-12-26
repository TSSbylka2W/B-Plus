use crate::error::CliError;
use bpc_bir::BirProgram;
use bpc_diagnostics::Diagnostic;
use bpc_hir::HirProgram;
use bpc_mir::MirProgram;
use bpc_parser::ast::{ItemKind, Program};
use bpc_resolver::Resolution;
use bpc_typecheck::CheckedProgram;
use std::fmt::Write;
use std::fs;

fn read(path: &str) -> Result<String, CliError> {
    fs::read_to_string(path).map_err(|error| CliError::io(format!("cannot read `{path}`: {error}")))
}

pub fn with_source<T, F>(path: &str, run: F) -> Result<T, CliError>
where
    F: FnOnce(&str, &str) -> Result<T, Vec<Diagnostic>>,
{
    let source = read(path)?;
    run(&source, path).map_err(CliError::Diagnostics)
}

fn parse_source(source: &str, file: &str) -> Result<Program, Vec<Diagnostic>> {
    bpc_parser::load_program(source, file)
}

pub fn frontend(
    source: &str,
    file: &str,
) -> Result<(Program, Resolution, CheckedProgram), Vec<Diagnostic>> {
    let (parsed, resolution, checked, _analysis) = frontend_with_analysis(source, file)?;
    Ok((parsed, resolution, checked))
}

pub fn frontend_with_analysis(
    source: &str,
    file: &str,
) -> Result<
    (
        Program,
        Resolution,
        CheckedProgram,
        bpc_strict::StrictAnalysis,
    ),
    Vec<Diagnostic>,
> {
    let parsed = parse_source(source, file)?;
    let resolution =
        bpc_resolver::resolve_program(&parsed, file).map_err(|error| error.into_diagnostics())?;
    let checked = bpc_typecheck::check_program(&parsed, &resolution, file)
        .map_err(|error| error.into_diagnostics())?;
    let analysis = bpc_strict::check_strict_with_analysis(&parsed, &resolution, &checked, file)
        .map_err(|error| error.into_diagnostics())?;
    Ok((parsed, resolution, checked, analysis))
}

fn lower_checked(
    parsed: &Program,
    resolution: &Resolution,
    checked: &CheckedProgram,
    analysis: &bpc_strict::StrictAnalysis,
    file: &str,
) -> Result<MirProgram, Vec<Diagnostic>> {
    let hir = bpc_hir::lower_program_with_proven_indices(
        parsed,
        resolution,
        checked,
        file,
        analysis.proven_indices(),
    )
    .map_err(|error| error.into_diagnostics())?;
    let bir = bpc_bir::lower_program(&hir, file).map_err(|error| error.into_diagnostics())?;
    let mut mir =
        bpc_mir::lower_program(&hir, &bir, file).map_err(|error| error.into_diagnostics())?;
    bpc_mir::optimize_program_with_granlund(&mut mir);
    bpc_mir::verify_program(&mir, file).map_err(|error| error.into_diagnostics())?;
    Ok(mir)
}

pub fn lower_parsed(program: &Program, file: &str) -> Result<MirProgram, Vec<Diagnostic>> {
    let resolution =
        bpc_resolver::resolve_program(program, file).map_err(|error| error.into_diagnostics())?;
    let checked = bpc_typecheck::check_program(program, &resolution, file)
        .map_err(|error| error.into_diagnostics())?;
    let analysis = bpc_strict::check_strict_with_analysis(program, &resolution, &checked, file)
        .map_err(|error| error.into_diagnostics())?;
    lower_checked(program, &resolution, &checked, &analysis, file)
}

pub fn lower_hir_source(source: &str, file: &str) -> Result<HirProgram, Vec<Diagnostic>> {
    let (parsed, resolution, checked, analysis) = frontend_with_analysis(source, file)?;
    bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        file,
        analysis.proven_indices(),
    )
    .map_err(|error| error.into_diagnostics())
}

pub fn lower_bir_source(source: &str, file: &str) -> Result<BirProgram, Vec<Diagnostic>> {
    let hir = lower_hir_source(source, file)?;
    bpc_bir::lower_program(&hir, file).map_err(|error| error.into_diagnostics())
}

pub fn lower_source(source: &str, file: &str) -> Result<MirProgram, Vec<Diagnostic>> {
    let (parsed, resolution, checked, analysis) = frontend_with_analysis(source, file)?;
    lower_checked(&parsed, &resolution, &checked, &analysis, file)
}

pub fn lower_source_unoptimized(source: &str, file: &str) -> Result<MirProgram, Vec<Diagnostic>> {
    let (parsed, resolution, checked, analysis) = frontend_with_analysis(source, file)?;
    let hir = bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        file,
        analysis.proven_indices(),
    )
    .map_err(|error| error.into_diagnostics())?;
    let bir = bpc_bir::lower_program(&hir, file).map_err(|error| error.into_diagnostics())?;
    bpc_mir::lower_program(&hir, &bir, file).map_err(|error| error.into_diagnostics())
}

pub fn lower_dll_source(
    source: &str,
    file: &str,
) -> Result<(MirProgram, Vec<String>), Vec<Diagnostic>> {
    let (parsed, resolution, checked, analysis) = frontend_with_analysis(source, file)?;
    let mut exports: Vec<String> = parsed
        .items()
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Function(function) if function.exported => Some(function.name.clone()),
            _ => None,
        })
        .collect();
    exports.sort();
    exports.dedup();
    let mir = lower_checked(&parsed, &resolution, &checked, &analysis, file)?;
    Ok((mir, exports))
}

pub fn lower_file(path: &str) -> Result<MirProgram, CliError> {
    with_source(path, lower_source)
}

pub fn dry_run(path: &str) -> Result<u8, CliError> {
    let program = with_source(path, lower_source_unoptimized)?;
    let findings = bpc_mir::dry_run_findings(&program);
    if findings.is_empty() {
        return crate::native::write_stdout(b"ok\n").map(|()| 0);
    }
    let mut text = String::new();
    for finding in &findings {
        let _ = writeln!(
            text,
            "{}: {} {}: {}[{}:{}]: {}",
            path,
            finding.code(),
            finding.label(),
            finding.function,
            finding.block,
            finding.instr,
            finding.detail
        );
    }
    crate::native::write_stdout(text.as_bytes()).map(|()| 1)
}
