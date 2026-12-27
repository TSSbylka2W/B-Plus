use crate::error::CliError;
use std::fmt::Write;

pub fn run() -> Result<String, CliError> {
    let host = if cfg!(windows) { "windows" } else { "linux" };
    let source = "fn main() { let x: i64 = 20 + 22 print_i64(x) }";
    let program = crate::pipeline::lower_source(source, "<doctor>").map_err(|diagnostics| {
        CliError::Runtime(format!(
            "self-test failed with {} diagnostics",
            diagnostics.len()
        ))
    })?;
    let pe = bpc_backend::compile_pe(&program)
        .map_err(|error| CliError::Runtime(format!("PE self-test failed: {error}")))?;
    let elf = bpc_backend::compile_elf(&program)
        .map_err(|error| CliError::Runtime(format!("ELF self-test failed: {error}")))?;
    if pe.len() < 64 || elf.len() < 64 {
        return Err(CliError::Runtime(
            "self-test produced an empty image".to_owned(),
        ));
    }
    let mut out = String::new();
    let _ = writeln!(out, "bpc {}", env!("CARGO_PKG_VERSION").replace('-', "."));
    let _ = writeln!(out, "host: {host}");
    let _ = writeln!(out, "targets: windows (pe-x64), linux (elf64-x64)");
    let _ = writeln!(
        out,
        "pipeline: parser, resolver, typecheck, hir, bir, mir, backend"
    );
    let llvm = bpc_llvm::clang_program().map_or_else(
        || "unavailable (release falls back to native)".to_owned(),
        |path| format!("available ({})", path.display()),
    );
    let _ = writeln!(out, "llvm: {llvm}");
    let _ = writeln!(
        out,
        "self-test: ok (pe {} bytes, elf {} bytes)",
        pe.len(),
        elf.len()
    );
    Ok(out)
}
