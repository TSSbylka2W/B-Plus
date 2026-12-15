use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(input) = args.next() else {
        return ExitCode::FAILURE;
    };
    let Some(output) = args.next() else {
        return ExitCode::FAILURE;
    };
    match emit(&input, &output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn emit(input: &str, output: &str) -> Result<(), String> {
    let source = std::fs::read_to_string(input).map_err(|error| error.to_string())?;
    let parsed = bpc_parser::parse_program(&source, input).map_err(|error| error.to_string())?;
    let resolution =
        bpc_resolver::resolve_program(&parsed, input).map_err(|error| error.to_string())?;
    let checked = bpc_typecheck::check_program(&parsed, &resolution, input)
        .map_err(|error| error.to_string())?;
    let hir = bpc_hir::lower_program(&parsed, &resolution, &checked, input)
        .map_err(|error| error.to_string())?;
    let bir = bpc_bir::lower_program(&hir, input).map_err(|error| error.to_string())?;
    let mir = bpc_mir::lower_program(&hir, &bir, input).map_err(|error| error.to_string())?;
    let image = bpc_backend::compile_elf(&mir).map_err(|error| error.to_string())?;
    std::fs::write(output, image).map_err(|error| error.to_string())
}
