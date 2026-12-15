use crate::error::CliError;
use bpc_diagnostics::Diagnostic;
use bpc_mir::MirProgram;
use std::fs;

pub fn lower_file(path: &str) -> Result<MirProgram, CliError> {
    let source = fs::read_to_string(path)
        .map_err(|error| CliError::io(format!("cannot read `{path}`: {error}")))?;
    lower_source(&source, path).map_err(CliError::Diagnostics)
}

pub fn lower_source(source: &str, file: &str) -> Result<MirProgram, Vec<Diagnostic>> {
    let parsed =
        bpc_parser::parse_program(source, file).map_err(|error| error.into_diagnostics())?;
    let resolution =
        bpc_resolver::resolve_program(&parsed, file).map_err(|error| error.into_diagnostics())?;
    let checked = bpc_typecheck::check_program(&parsed, &resolution, file)
        .map_err(|error| error.into_diagnostics())?;
    let hir = bpc_hir::lower_program(&parsed, &resolution, &checked, file)
        .map_err(|error| error.into_diagnostics())?;
    let bir = bpc_bir::lower_program(&hir, file).map_err(|error| error.into_diagnostics())?;
    let mir = bpc_mir::lower_program(&hir, &bir, file).map_err(|error| error.into_diagnostics())?;
    bpc_mir::verify_program(&mir, file).map_err(|error| error.into_diagnostics())?;
    Ok(mir)
}
