use crate::{MirInstr, MirProgram, MirTerminator};
use bpc_bir::BirProgram;
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;
use bpc_typecheck::check_program;

fn lower_bir_to_mir(hir: &bpc_hir::HirProgram, bir: &BirProgram) -> Result<MirProgram, String> {
    match crate::lower_program(hir, bir, "test.b+") {
        Ok(mir) => {
            if let Err(error) = crate::verify_program(&mir, "test.b+") {
                return Err(format!("verify failed: {:?}", error.diagnostics()));
            }
            Ok(mir)
        }
        Err(error) => Err(format!("mir failed: {:?}", error.diagnostics())),
    }
}

fn lower_source(source: &str) -> MirProgram {
    let parsed = match parse_program(source, "test.b+") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    };
    let resolution = match resolve_program(&parsed, "test.b+") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(&parsed, &resolution, "test.b+") {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {:?}", error.diagnostics()),
    };
    let hir = match bpc_hir::lower_program(&parsed, &resolution, &checked, "test.b+") {
        Ok(hir) => hir,
        Err(error) => panic!("hir failed: {:?}", error.diagnostics()),
    };
    let bir = match bpc_bir::lower_program(&hir, "test.b+") {
        Ok(bir) => bir,
        Err(error) => panic!("bir failed: {:?}", error.diagnostics()),
    };
    match lower_bir_to_mir(&hir, &bir) {
        Ok(mir) => mir,
        Err(message) => panic!("{message}"),
    }
}

fn function<'a>(program: &'a MirProgram, name: &str) -> &'a crate::MirFunction {
    program
        .functions
        .iter()
        .find(|function| function.name == name)
        .expect("function")
}

#[test]
fn lowers_straight_line_function() {
    let program = lower_source(
        "fn add(a: i64, b: i64) -> i64 { let sum = a + b return sum }\nfn main() { print_i64(add(1, 2)) }",
    );
    let add = function(&program, "add");
    assert_eq!(add.params.len(), 2);
    assert_eq!(add.blocks.len(), 1);
    assert!(
        add.blocks
            .iter()
            .flat_map(|block| &block.instrs)
            .any(|instr| matches!(instr, MirInstr::Binary { .. }))
    );
    assert!(matches!(
        add.blocks[0].terminator,
        Some(MirTerminator::Return(Some(_)))
    ));
    let main = function(&program, "main");
    assert!(
        main.blocks
            .iter()
            .flat_map(|block| &block.instrs)
            .any(|instr| matches!(instr, MirInstr::Call { .. }))
    );
    assert_ne!(program.builtins.len(), 0);
}

#[test]
fn lowers_branches_and_short_circuit() {
    let program = lower_source(
        "fn choose(a: i64, b: bool) -> i64 { if a > 0 and b or a == 0 { return 1 } else { return 2 } }",
    );
    let choose = function(&program, "choose");
    assert!(choose.blocks.len() >= 5);
    for block in &choose.blocks {
        assert!(block.terminator.is_some());
    }
    assert!(
        choose
            .blocks
            .iter()
            .filter_map(|block| block.terminator.as_ref())
            .any(|term| matches!(term, MirTerminator::Branch { .. }))
    );
}

#[test]
fn lowers_all_loop_forms() {
    let program = lower_source(
        "fn loops() -> i64 {\n var total: i64 = 0\n for i in 0..4 { total += i }\n for j = 0; j < 3; j += 1 { if j == 1 { continue } total += j }\n while total > 0 { total -= 1 if total == 2 { break } }\n loop { break }\n return total\n}",
    );
    let loops = function(&program, "loops");
    assert!(loops.blocks.len() >= 10);
    assert!(
        loops
            .blocks
            .iter()
            .any(|block| matches!(block.terminator, Some(MirTerminator::Branch { .. })))
    );
}

#[test]
fn lowers_match_patterns_and_guards() {
    let program = lower_source(
        "enum Color { Red, Green, Blue }\nfn score(c: Color, n: i64) -> i64 {\n match c {\n  Color.Red => { return 10 }\n  Color.Green if n > 0 => { return 20 }\n  other => { return 30 }\n }\n}\nfn pick(n: i64) -> i64 { match n { 0 => { return 1 } 7 => { return 2 } _ => { return 3 } } }",
    );
    let score = function(&program, "score");
    assert!(score.blocks.len() >= 8);
    assert!(
        score
            .blocks
            .iter()
            .flat_map(|block| &block.instrs)
            .any(|instr| matches!(instr, MirInstr::Const { .. }))
    );
    let pick = function(&program, "pick");
    assert!(pick.blocks.len() >= 6);
}

#[test]
fn lowers_aggregates_calls_and_places() {
    let program = lower_source(
        "struct Point { x: i64 y: i64 }\nfn make(x: i64) -> Point { var p = Point { y: 2, x: x } p.x = 5 return p }\nfn main() {\n let p = make(1)\n let arr = [1, 2, 3]\n let f = p.x as i32\n let mut total = arr[1] + 1\n total += p.y\n print_i64(total)\n}",
    );
    let make = function(&program, "make");
    assert!(make.sret.is_some());
    assert_ne!(make.slots.len(), 0);
    let instrs: Vec<&MirInstr> = make.blocks.iter().flat_map(|block| &block.instrs).collect();
    assert!(
        instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::Store { .. }))
    );
    let main = function(&program, "main");
    let instrs: Vec<&MirInstr> = main.blocks.iter().flat_map(|block| &block.instrs).collect();
    assert!(
        instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::Call { sret: Some(_), .. }))
    );
    assert!(
        instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::Index { .. }))
    );
    assert!(
        instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::Cast { .. }))
    );
    assert!(
        instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::Offset { .. }))
    );
}

#[test]
fn lowers_every_example_function() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut pending: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    pending.sort();
    let mut checked = 0_usize;
    let mut failures = Vec::new();
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            if let Ok(children) = std::fs::read_dir(&path) {
                pending.extend(children.flatten().map(|entry| entry.path()));
            }
            continue;
        }
        if path.extension().and_then(std::ffi::OsStr::to_str) != Some("b+") {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        checked += 1;
        let file = path.to_string_lossy();
        let parsed = match parse_program(&source, &file) {
            Ok(program) => program,
            Err(error) => {
                failures.push(format!(
                    "{} parse: {:?}",
                    path.display(),
                    error.diagnostics()
                ));
                continue;
            }
        };
        let resolution = match resolve_program(&parsed, &file) {
            Ok(resolution) => resolution,
            Err(error) => {
                failures.push(format!(
                    "{} resolve: {:?}",
                    path.display(),
                    error.diagnostics()
                ));
                continue;
            }
        };
        let typed = match check_program(&parsed, &resolution, &file) {
            Ok(typed) => typed,
            Err(error) => {
                failures.push(format!(
                    "{} typecheck: {:?}",
                    path.display(),
                    error.diagnostics()
                ));
                continue;
            }
        };
        let hir = match bpc_hir::lower_program(&parsed, &resolution, &typed, &file) {
            Ok(hir) => hir,
            Err(error) => {
                failures.push(format!("{} hir: {:?}", path.display(), error.diagnostics()));
                continue;
            }
        };
        let bir = match bpc_bir::lower_program(&hir, &file) {
            Ok(bir) => bir,
            Err(error) => {
                failures.push(format!("{} bir: {:?}", path.display(), error.diagnostics()));
                continue;
            }
        };
        if let Err(message) = lower_bir_to_mir(&hir, &bir) {
            failures.push(format!("{} mir: {message}", path.display()));
        }
    }
    assert!(checked > 0, "no example files found");
    assert!(failures.is_empty(), "mir failures: {failures:#?}");
}
