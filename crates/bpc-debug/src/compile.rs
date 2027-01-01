use crate::info::{DebugInfo, FunctionInfo, ParamInfo};
use bpc_diagnostics::Diagnostic;
use bpc_hir::HirProgram;
use bpc_mir::{MirDebugFunction, MirDebugMap, MirProgram};
use bpc_source::LineIndex;
use std::collections::BTreeMap;

pub struct DebugProgram {
    pub mir: MirProgram,
    pub info: DebugInfo,
}

pub struct Compiled {
    pub hir: HirProgram,
    pub bir: bpc_bir::BirProgram,
    pub mir: MirProgram,
    pub map: MirDebugMap,
}

pub fn compile_debug(source: &str, file: &str) -> Result<DebugProgram, Vec<Diagnostic>> {
    let compiled = compile_frontend(source, file)?;
    let info = build_info(
        &compiled.mir,
        &compiled.map,
        &compiled.hir,
        source,
        file,
    );
    Ok(DebugProgram {
        mir: compiled.mir,
        info,
    })
}

pub fn compile_frontend(source: &str, file: &str) -> Result<Compiled, Vec<Diagnostic>> {
    let parsed = bpc_parser::load_program(source, file)?;
    let resolution =
        bpc_resolver::resolve_program(&parsed, file).map_err(|error| error.into_diagnostics())?;
    let checked = typecheck_source(&parsed, &resolution, file, source)?;
    let analysis = bpc_strict::check_strict_with_cache(
        &parsed,
        &resolution,
        &checked,
        file,
        None,
        &BTreeMap::new(),
    )
    .map_err(|error| error.into_diagnostics())?
    .analysis;
    let hard = bpc_strict::check_hard_style_with_source(&parsed, &resolution, &checked, file, source);
    if !hard.is_empty() {
        return Err(hard);
    }
    let hir = bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        file,
        analysis.proven_indices(),
    )
    .map_err(|error| error.into_diagnostics())?;
    let bir = bpc_bir::lower_program(&hir, file).map_err(|error| error.into_diagnostics())?;
    let (mir, map) = bpc_mir::lower_program_with_debug(&hir, &bir, file)
        .map_err(|error| error.into_diagnostics())?;
    Ok(Compiled { hir, bir, mir, map })
}

fn typecheck_source(
    parsed: &bpc_parser::ast::Program,
    resolution: &bpc_resolver::Resolution,
    file: &str,
    source: &str,
) -> Result<bpc_typecheck::CheckedProgram, Vec<Diagnostic>> {
    match bpc_typecheck::check_program(parsed, resolution, file) {
        Ok(checked) => Ok(checked),
        Err(error) => {
            let mut diagnostics = error.into_diagnostics();
            diagnostics
                .extend(bpc_strict::check_hard_style_syntax_with_source(parsed, file, source));
            Err(diagnostics)
        }
    }
}

fn build_info(
    mir: &MirProgram,
    map: &MirDebugMap,
    hir: &HirProgram,
    source: &str,
    file: &str,
) -> DebugInfo {
    let index = LineIndex::new(source);
    let functions = map
        .functions
        .iter()
        .map(|debug| function_info(mir, hir, debug, &index))
        .collect();
    DebugInfo {
        file: file.to_owned(),
        lines: source.lines().map(str::to_owned).collect(),
        functions,
    }
}

fn function_info(
    mir: &MirProgram,
    hir: &HirProgram,
    debug: &MirDebugFunction,
    index: &LineIndex,
) -> FunctionInfo {
    let mir_function = mir.functions.iter().find(|item| item.id == debug.id);
    let hir_function = hir.functions.iter().find(|item| item.id == debug.id);
    let mut params = Vec::new();
    if let (Some(mir_function), Some(hir_function)) = (mir_function, hir_function) {
        for (position, local) in hir_function.params.iter().enumerate() {
            let Some(vreg) = mir_function.params.get(position) else {
                continue;
            };
            let name = HirProgram::local(hir_function, *local)
                .map_or_else(|| format!("arg{position}"), |item| item.name.clone());
            let ty = mir_function
                .vregs
                .get(vreg.index())
                .map_or_else(|| "Any".to_owned(), |item| format!("{:?}", item.ty));
            params.push(ParamInfo {
                name,
                vreg: vreg.index(),
                ty,
            });
        }
    }
    let (blocks, columns) = source_map(&debug.blocks, index);
    let vreg_types = mir_function.map_or_else(Vec::new, |function| {
        function
            .vregs
            .iter()
            .map(|item| format!("{:?}", item.ty))
            .collect()
    });
    FunctionInfo {
        id: debug.id,
        name: debug.name.clone(),
        entry: mir_function.map_or(0, |function| function.entry.index()),
        params,
        vreg_types,
        blocks,
        columns,
    }
}

fn source_map(spans: &[Vec<bpc_diagnostics::ByteSpan>], index: &LineIndex) -> (Vec<Vec<u32>>, Vec<Vec<u32>>) {
    let mut lines = Vec::with_capacity(spans.len());
    let mut columns = Vec::with_capacity(spans.len());
    for row in spans {
        let mut line_row = Vec::with_capacity(row.len());
        let mut column_row = Vec::with_capacity(row.len());
        for span in row {
            if span.is_empty() {
                line_row.push(0);
                column_row.push(0);
            } else {
                let position = index.position(span.start());
                line_row.push(position.line());
                column_row.push(position.column());
            }
        }
        lines.push(line_row);
        columns.push(column_row);
    }
    (lines, columns)
}
