use crate::emit;

fn ir(source: &str) -> String {
    let parsed = match bpc_parser::parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    };
    let resolution = match bpc_resolver::resolve_program(&parsed, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match bpc_typecheck::check_program(&parsed, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {:?}", error.diagnostics()),
    };
    let analysis = match bpc_strict::check_strict_with_analysis(
        &parsed,
        &resolution,
        &checked,
        "test.bplus",
    ) {
        Ok(analysis) => analysis,
        Err(error) => panic!("strict failed: {:?}", error.diagnostics()),
    };
    let hir = match bpc_hir::lower_program_with_proven_indices(
        &parsed,
        &resolution,
        &checked,
        "test.bplus",
        analysis.proven_indices(),
    ) {
        Ok(hir) => hir,
        Err(error) => panic!("hir failed: {:?}", error.diagnostics()),
    };
    let bir = match bpc_bir::lower_program(&hir, "test.bplus") {
        Ok(bir) => bir,
        Err(error) => panic!("bir failed: {:?}", error.diagnostics()),
    };
    let mut mir = match bpc_mir::lower_program(&hir, &bir, "test.bplus") {
        Ok(mir) => mir,
        Err(error) => panic!("mir failed: {:?}", error.diagnostics()),
    };
    bpc_mir::optimize_program(&mut mir);
    match emit(&mir) {
        Ok(text) => text,
        Err(error) => panic!("emit failed: {error}"),
    }
}

#[test]
fn emits_optnone_for_secret_functions() {
    let text = ir("#[secret] fn keyed(x: i64) -> i64 { return x * 7 + 3 }\n\
         fn outer(x: i64) -> i64 { return keyed(x) + 1 }\n\
         fn main() {\n\
             let p: i64 = mem_alloc(8)\n\
             if p == 0 { return }\n\
             mem_mark_secret(p)\n\
             let eq: bool = mem_const_eq(p, p, 8)\n\
             if eq { print_i64(outer(1)) }\n\
             let w: i64 = mem_free_secret(p, 8)\n\
             print_i64(w)\n\
         }\n");
    assert!(
        text.contains(
            "attributes #1 = { nounwind willreturn optnone noinline \"target-features\"=\"+avx2,+bmi2,+popcnt,+aes\" }"
        ),
        "{text}"
    );
    for runtime in [
        "define fastcc i64 @bpc_rt_mem_free_secret(",
        "define fastcc i64 @bpc_rt_mem_const_eq(",
        "define fastcc i64 @bpc_rt_mem_mark_secret(",
    ] {
        let line = text
            .lines()
            .find(|line| line.starts_with(runtime))
            .unwrap_or("");
        assert!(line.ends_with("#1 {"), "{runtime}: {text}");
    }
    let secret_defs = text
        .lines()
        .filter(|line| line.starts_with("define ") && line.ends_with("#1 {"))
        .count();
    assert!(secret_defs >= 6, "{secret_defs}: {text}");
    let print_line = text
        .lines()
        .find(|line| line.starts_with("define fastcc i64 @bpc_rt_print_i64"))
        .unwrap_or("");
    assert!(!print_line.contains("#1"), "{text}");
}
