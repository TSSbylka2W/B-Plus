use bpc_diagnostics::{Diagnostic, Severity, Stage};
use bpc_mir::{MirFunction, MirInstr, MirProgram};
use bpc_parser::ast::{ItemKind, Program};

fn function_is_vectorized(function: &MirFunction) -> bool {
    if function
        .vregs
        .iter()
        .any(|vreg| matches!(vreg.ty, bpc_typecheck::Ty::Vector { .. }))
    {
        return true;
    }
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .any(|instr| {
            matches!(
                instr,
                MirInstr::VectorBinary { .. }
                    | MirInstr::VectorUnary { .. }
                    | MirInstr::VectorCompare { .. }
                    | MirInstr::VectorSimd { .. }
                    | MirInstr::ScanEq { .. }
                    | MirInstr::ShuffleLut { .. }
            )
        })
}

fn matching_function<'a>(mir: &'a MirProgram, name: &str) -> Option<&'a MirFunction> {
    mir.functions.iter().find(|function| {
        function.name == name
            || function.name.starts_with(&format!("{name}::"))
            || function.name.starts_with(&format!("{name}<"))
    })
}

pub fn check(parsed: &Program, mir: &MirProgram, file: &str) -> Vec<Diagnostic> {
    let root_end = parsed
        .source_files()
        .first()
        .map_or(u32::MAX, |root| root.end);
    let mut out = Vec::new();
    for item in parsed.items() {
        if item.span.end() > root_end {
            continue;
        }
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        let hot = function
            .attributes
            .iter()
            .any(|attribute| attribute.name == "hot_path");
        if !hot {
            continue;
        }
        let Some(mir_function) = matching_function(mir, &function.name) else {
            continue;
        };
        if function_is_vectorized(mir_function) {
            continue;
        }
        let reason = format!(
            "function `{}` is marked #[hot_path] but MIR optimization produced no vectorized instruction (no u8x16/u8x32/BitPlane<256> operation and no auto-vectorized or tiled loop)",
            function.name
        );
        if let Ok(diagnostic) = Diagnostic::try_new("E0524", Severity::Error, Stage::Mir, reason) {
            out.push(
                diagnostic
                    .with_file(file.to_owned())
                    .with_span(item.span)
                    .with_help(
                        "use explicit u8x16/u8x32/BitPlane<256> SIMD over static i64[0..N] ranges, or remove #[hot_path] from scalar code",
                    ),
            );
        }
    }
    out
}
