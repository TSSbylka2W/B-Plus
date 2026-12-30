use bpc_diagnostics::Diagnostic;
use bpc_mir::MirProgram;

pub fn lower_source(source: &str, file: &str) -> Result<MirProgram, Vec<Diagnostic>> {
    let parsed = bpc_parser::load_program(source, file)?;
    let resolution =
        bpc_resolver::resolve_program(&parsed, file).map_err(|error| error.into_diagnostics())?;
    let checked = bpc_typecheck::check_program(&parsed, &resolution, file)
        .map_err(|error| error.into_diagnostics())?;
    let analysis = bpc_strict::check_strict_with_analysis(&parsed, &resolution, &checked, file)
        .map_err(|error| error.into_diagnostics())?;
    let hir = bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        file,
        analysis.proven_indices(),
    )
    .map_err(|error| error.into_diagnostics())?;
    let bir = bpc_bir::lower_program(&hir, file).map_err(|error| error.into_diagnostics())?;
    let mut mir =
        bpc_mir::lower_program(&hir, &bir, file).map_err(|error| error.into_diagnostics())?;
    bpc_mir::optimize_program(&mut mir);
    bpc_mir::verify_program(&mir, file).map_err(|error| error.into_diagnostics())?;
    bpc_mir::verify_linear(&mir, file).map_err(|error| error.into_diagnostics())?;
    Ok(mir)
}

pub fn summarize_diagnostics(diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .map(|item| format!("{}: {}", item.id(), item.message()))
        .collect::<Vec<_>>()
        .join("; ")
}
