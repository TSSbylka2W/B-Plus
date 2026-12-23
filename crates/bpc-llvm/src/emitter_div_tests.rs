use crate::emit;
use bpc_parser::ast::Program;
use bpc_resolver::Resolution;
use bpc_typecheck::CheckedProgram;

fn parse(source: &str) -> Program {
    match bpc_parser::parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}

fn resolve(program: &Program) -> Resolution {
    match bpc_resolver::resolve_program(program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    }
}

fn check(program: &Program, resolution: &Resolution) -> CheckedProgram {
    match bpc_typecheck::check_program(program, resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {:?}", error.diagnostics()),
    }
}

fn lower(source: &str) -> bpc_mir::MirProgram {
    let parsed = parse(source);
    let resolution = resolve(&parsed);
    let checked = check(&parsed, &resolution);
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
    if let Err(error) = bpc_mir::verify_program(&mir, "test.bplus") {
        panic!("verify failed: {:?}", error.diagnostics());
    }
    mir
}

fn ir(source: &str) -> String {
    let program = lower(source);
    match emit(&program) {
        Ok(text) => text,
        Err(error) => panic!("emit failed: {error}"),
    }
}

#[test]
fn guards_division_by_zero_and_overflow() {
    let source = "fn main() {\n\
        let a: i64 = read_i64()\n\
        let b: i64 = read_i64()\n\
        if b != 0 {\n\
            print_i64(a / b)\n\
            print_i64(a % b)\n\
        }\n\
    }\n";
    let text = ir(source);
    assert!(text.contains("icmp eq i64"), "{text}");
    assert!(text.contains(" = icmp eq i64"), "{text}");
    assert!(text.contains(", 0"), "{text}");
    assert!(
        text.contains("declare void @bpc_c_abort() noreturn"),
        "{text}"
    );
    assert!(text.contains("call void @bpc_c_abort()"), "{text}");
    assert!(
        text.contains("icmp eq i64") && text.contains("-9223372036854775808"),
        "{text}"
    );
    assert!(
        text.contains("icmp eq i64") && text.contains(", -1"),
        "{text}"
    );
    assert!(text.contains(" = sdiv i64 "), "{text}");
    assert!(text.contains(" = srem i64 "), "{text}");
    assert!(
        text.contains(" = phi i64 [ -9223372036854775808,"),
        "{text}"
    );
    assert!(text.contains(" = phi i64 [ 0,"), "{text}");
}

#[test]
fn keeps_checked_division_in_one_merge_block() {
    let source = "fn main() {\n\
        let a: i64 = read_i64()\n\
        let b: i64 = read_i64()\n\
        if b != 0 {\n\
            print_i64(a / b)\n\
            print_i64(a % b)\n\
        }\n\
    }\n";
    let text = ir(source);
    assert!(
        text.contains(" = phi i64 [ -9223372036854775808,"),
        "{text}"
    );
    assert!(text.contains(" = phi i64 [ 0,"), "{text}");
    assert_eq!(
        text.matches(" = sdiv i64 ").count(),
        text.matches(" = srem i64 ").count(),
        "{text}"
    );
    assert!(text.contains(" = sdiv i64 "), "{text}");
    assert!(text.contains(" = srem i64 "), "{text}");
}

#[test]
fn narrows_small_unsigned_remainder_to_i32() {
    let source = "fn main() {\n\
        var i: i64 = 1\n\
        var sum: i64 = 0\n\
        while i <= 1000 {\n\
            sum += i % 97\n\
            i += 1\n\
        }\n\
        print_i64(sum)\n\
        }\n";
    let text = ir(source);
    assert!(text.contains(" = trunc i64 "), "{text}");
    assert!(text.contains(" = urem i16 "), "{text}");
    assert!(text.contains(" = zext i16 "), "{text}");
    assert!(!text.contains(" = urem i64 "), "{text}");
}

#[test]
fn narrows_large_unsigned_remainder_to_i32() {
    let source = "fn main() {\n\
        var i: i64 = 1\n\
        var sum: i64 = 0\n\
        while i <= 100000 {\n\
            sum += i % 97\n\
            i += 1\n\
        }\n\
        print_i64(sum)\n\
        }\n";
    let text = ir(source);
    assert!(text.contains(" = trunc i64 "), "{text}");
    assert!(text.contains(" = urem i32 "), "{text}");
    assert!(text.contains(" = zext i32 "), "{text}");
    assert!(!text.contains(" = urem i64 "), "{text}");
}
