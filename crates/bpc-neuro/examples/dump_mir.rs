use std::fmt::Write as _;

fn lower(source: &str, file: &str) -> Result<bpc_mir::MirProgram, String> {
    let parsed = bpc_parser::load_program(source, file).map_err(|items| format!("{items:?}"))?;
    let resolution = bpc_resolver::resolve_program(&parsed, file)
        .map_err(|error| format!("{error:?}"))?;
    let checked = bpc_typecheck::check_program(&parsed, &resolution, file)
        .map_err(|error| format!("{error:?}"))?;
    let analysis = bpc_strict::check_strict_with_analysis(&parsed, &resolution, &checked, file)
        .map_err(|error| format!("{error:?}"))?;
    let hir = bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        file,
        analysis.proven_indices(),
    )
    .map_err(|error| format!("{error:?}"))?;
    let bir = bpc_bir::lower_program(&hir, file).map_err(|error| format!("{error:?}"))?;
    bpc_mir::lower_program(&hir, &bir, file).map_err(|error| format!("{error:?}"))
}

fn dump(program: &bpc_mir::MirProgram) -> String {
    let mut out = String::new();
    for function in &program.functions {
        let _ = writeln!(out, "FN {} params={:?} vregs={}", function.name, function.params, function.vregs.len());
        for (index, info) in function.vregs.iter().enumerate() {
            let _ = writeln!(out, "  v{index}: {:?}", info.ty);
        }
        for (index, block) in function.blocks.iter().enumerate() {
            let _ = writeln!(out, "  B{index}{{");
            for instr in &block.instrs {
                let _ = writeln!(out, "    {:?}", instr);
            }
            let _ = writeln!(out, "    -> {:?}", block.terminator);
            let _ = writeln!(out, "  }}");
        }
    }
    out
}

fn main() {
    let source = "fn work(n: i64[0..8]) -> i64 {\n    var acc: i64 = 0\n    for i in 0..n {\n        acc = acc + i * i\n    }\n    return acc\n}\n\nfn main() {\n    print_i64(work(5))\n}\n";
    let mut out = String::new();
    match lower(source, "dump.bplus") {
        Ok(mut program) => {
            out.push_str("=== LOWERED ===\n");
            out.push_str(&dump(&program));
            bpc_mir::optimize_program_with_options(
                &mut program,
                &bpc_mir::OptimizeOptions::default(),
            );
            out.push_str("=== OPTIMIZED ===\n");
            out.push_str(&dump(&program));
        }
        Err(error) => {
            let _ = writeln!(out, "ERR {error}");
        }
    }
    print!("{out}");
}
