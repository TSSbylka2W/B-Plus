use bpc_diagnostics::Diagnostic;
use bpc_mir::{MirProgram, OptimizeOptions};

fn diagnostics_text(items: &[Diagnostic]) -> String {
    items.first().map_or_else(
        || "unknown diagnostic".to_owned(),
        |item| format!("{}: {}", item.id(), item.message()),
    )
}

fn lower(source: &str, file: &str) -> Result<MirProgram, String> {
    let parsed =
        bpc_parser::load_program(source, file).map_err(|items| diagnostics_text(&items))?;
    let resolution = bpc_resolver::resolve_program(&parsed, file)
        .map_err(|error| diagnostics_text(&error.into_diagnostics()))?;
    let checked = bpc_typecheck::check_program(&parsed, &resolution, file)
        .map_err(|error| diagnostics_text(&error.into_diagnostics()))?;
    let analysis = bpc_strict::check_strict_with_analysis(&parsed, &resolution, &checked, file)
        .map_err(|error| diagnostics_text(&error.into_diagnostics()))?;
    let hir = bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        file,
        analysis.proven_indices(),
    )
    .map_err(|error| diagnostics_text(&error.into_diagnostics()))?;
    let bir = bpc_bir::lower_program(&hir, file)
        .map_err(|error| diagnostics_text(&error.into_diagnostics()))?;
    bpc_mir::lower_program(&hir, &bir, file)
        .map_err(|error| diagnostics_text(&error.into_diagnostics()))
}

fn main() {
    let path = std::env::args().nth(1).expect("path");
    let flags: u8 = std::env::args()
        .nth(2)
        .and_then(|value| value.parse().ok())
        .unwrap_or(2);
    let source = std::fs::read_to_string(&path).expect("read source");
    let mut program = lower(&source, "probe.bplus").expect("lower");
    let options = OptimizeOptions {
        flags,
        ..OptimizeOptions::default()
    };
    bpc_mir::optimize_program_with_options(&mut program, &options);
    if let Err(error) = bpc_mir::verify_program(&program, "probe.bplus") {
        eprintln!(
            "verify_fail: {:?}",
            error
                .diagnostics()
                .first()
                .map_or_default(|d| d.message().to_owned())
        );
    }
    for function in &program.functions {
        eprintln!(
            "=== fn {} blocks={} ===",
            function.name,
            function.blocks.len()
        );
        for (index, block) in function.blocks.iter().enumerate() {
            eprintln!("b{index} term={:?}", block.terminator);
            for instr in &block.instrs {
                eprintln!("  {}", short(instr));
            }
        }
    }
}

fn short(instr: &bpc_mir::MirInstr) -> String {
    use bpc_mir::MirInstr as I;
    match instr {
        I::Const { dest, value } => format!("Const r{} = {:?}", dest.index(), value),
        I::Copy { dest, source } => format!("Copy r{} = r{}", dest.index(), source.index()),
        I::Binary {
            dest,
            op,
            left,
            right,
        } => {
            format!(
                "Binary r{} = r{} {:?} r{}",
                dest.index(),
                left.index(),
                op,
                right.index()
            )
        }
        I::Select {
            dest,
            condition,
            then_value,
            else_value,
        } => format!(
            "Select r{} = r{} ? r{} : r{}",
            dest.index(),
            condition.index(),
            then_value.index(),
            else_value.index()
        ),
        I::Load { dest, address, ty } => {
            format!("Load r{} = [{:?}] r{}", dest.index(), ty, address.index())
        }
        I::Store { address, value, ty } => {
            format!("Store [{:?}] r{} = r{}", ty, address.index(), value.index())
        }
        I::SlotAddr { dest, slot } => format!("SlotAddr r{} = slot{}", dest.index(), slot.index()),
        I::Index {
            dest,
            base,
            index,
            scale,
        } => {
            format!(
                "Index r{} = r{}[r{}*{}]",
                dest.index(),
                base.index(),
                index.index(),
                scale
            )
        }
        I::Offset { dest, base, bytes } => {
            format!("Offset r{} = r{}+{}", dest.index(), base.index(), bytes)
        }
        other => format!("{:?}", std::mem::discriminant(other)),
    }
}
