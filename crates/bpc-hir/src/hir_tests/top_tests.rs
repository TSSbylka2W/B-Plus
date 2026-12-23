use super::{function, lower_source};
use crate::{HirExprKind, HirStmtKind};
use bpc_parser::{load_program, parse_program};
use bpc_resolver::resolve_program;
use bpc_typecheck::{IntKind, Ty, check_program};

#[test]
fn lowers_states_transitions_and_fires() {
    let program = lower_source(
        "state Idle {\n var visits = 0\n on ping [visits < 3] -> Active { visits += 1 }\n entry { print(\"idle\") }\n exit { print(\"bye\") }\n}\nstate Active {\n entry { print(\"active\") }\n}\nfire ping",
    );
    assert_eq!(program.states.len(), 2);
    assert_eq!(program.globals.len(), 1);
    assert_eq!(program.globals[0].name, "visits");
    assert_eq!(program.globals[0].ty, Ty::Int(IntKind::I64));
    assert!(program.globals[0].init.is_some());
    let idle = &program.states[0];
    assert_eq!(idle.variables, vec![crate::GlobalId::new(0)]);
    assert_eq!(idle.entries.len(), 1);
    assert_eq!(idle.exits.len(), 1);
    assert_eq!(idle.transitions.len(), 1);
    let transition = &idle.transitions[0];
    assert_eq!(transition.event, "ping");
    assert!(transition.event_def.is_some());
    assert!(transition.guard.is_some());
    assert_eq!(
        transition.target,
        crate::HirStateTarget::State(crate::StateId::new(1))
    );
    let body = transition.body.as_ref().expect("transition body");
    let Some(HirStmtKind::Expr(assign)) = body.statements.first().map(|stmt| &stmt.kind) else {
        panic!("expected assignment");
    };
    let HirExprKind::Assign { target, .. } = &assign.kind else {
        panic!("expected assignment expression");
    };
    assert_eq!(target.kind, HirExprKind::Global(crate::GlobalId::new(0)));
    assert_eq!(program.fires.len(), 1);
    assert_eq!(program.fires[0].event, "ping");
    assert!(program.fires[0].event_def.is_some());
}

#[test]
fn lowers_pipeline_properties_and_symbols() {
    let program = lower_source(
        "pipeline P {\n resource scene {\n  type = input\n  format = \"rgba8\"\n }\n pass bright {\n  shader = \"b.hlsl\"\n  read = scene\n  write = scene\n  dispatch(8, 8, 1)\n }\n}",
    );
    assert_eq!(program.pipelines.len(), 1);
    let pipeline = &program.pipelines[0];
    assert_eq!(pipeline.name, "P");
    assert_eq!(pipeline.resources.len(), 1);
    assert_eq!(pipeline.resources[0].statements.len(), 2);
    let HirStmtKind::PropertyAssign { target, value } = &pipeline.resources[0].statements[0].kind
    else {
        panic!("expected property assignment");
    };
    assert_eq!(target, "type");
    assert!(matches!(
        &value.kind,
        HirExprKind::Opaque {
            name,
            def: Some(_)
        } if name == "input"
    ));
    let pass = &pipeline.passes[0];
    assert_eq!(pass.statements.len(), 4);
    let HirStmtKind::Expr(call) = &pass.statements[3].kind else {
        panic!("expected dispatch call");
    };
    let HirExprKind::Call { callee, args } = &call.kind else {
        panic!("expected call expression");
    };
    assert!(matches!(
        &callee.kind,
        HirExprKind::Opaque { name, .. } if name == "dispatch"
    ));
    assert_eq!(args.len(), 3);
}

#[test]
fn reports_unparseable_integer_literals() {
    let source = "fn main() { let x = 340282366920938463463374607431768211456 }";
    let program = match parse_program(source, "bad.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    };
    let resolution = match resolve_program(&program, "bad.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    let checked = match check_program(&program, &resolution, "bad.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {:?}", error.diagnostics()),
    };
    let Err(error) = crate::lower_program(&program, &resolution, &checked, "bad.bplus") else {
        panic!("expected lowering to fail");
    };
    let codes: Vec<&str> = error
        .diagnostics()
        .iter()
        .map(bpc_diagnostics::Diagnostic::id)
        .collect();
    assert_eq!(codes, vec!["E0502"]);
}

#[test]
fn lowers_every_example_file() {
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
        if path.extension().and_then(std::ffi::OsStr::to_str) != Some("bplus") {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        checked += 1;
        let file = path.to_string_lossy();
        let parsed = match load_program(&source, &file) {
            Ok(program) => program,
            Err(diagnostics) => {
                failures.push(format!("{} parse: {diagnostics:?}", path.display()));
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
        if let Err(error) = crate::lower_program(&parsed, &resolution, &typed, &file) {
            failures.push(format!("{} hir: {:?}", path.display(), error.diagnostics()));
        }
    }
    assert!(checked > 0, "no example files found");
    assert!(failures.is_empty(), "hir failures: {failures:#?}");
}

#[test]
fn lowers_function_local_through_let_chain() {
    let program = lower_source(
        "fn f(x: i64) -> i64 { let y = x let z = y * 2 return z }\nfn main() { print_i64(f(3)) }",
    );
    let f = function(&program, "f");
    assert_eq!(f.locals.len(), 3);
    assert_eq!(f.locals[1].name, "y");
    assert_eq!(f.locals[2].name, "z");
    let Some(HirStmtKind::Let {
        init: Some(init), ..
    }) = f.body.statements.get(1).map(|s| &s.kind)
    else {
        panic!("expected let");
    };
    let HirExprKind::Binary { left, .. } = &init.kind else {
        panic!("expected binary");
    };
    assert_eq!(left.kind, HirExprKind::Local(crate::LocalId::new(1)));
    assert!(matches!(
        &f.body.statements[2].kind,
        HirStmtKind::Expr(expr)
            if matches!(expr.kind, HirExprKind::Return(Some(_)))
    ));
    assert_eq!(
        program
            .functions
            .last()
            .map(|function| function.name.as_str()),
        Some("main")
    );
}

#[test]
fn lowers_gpu_attributes_to_neuro_flags() {
    let program = lower_source(
        "#[gpu]\nfn gpu_step(x: i64) -> i64 { return x }\n#[gpu(persistent)]\nfn gpu_resident(x: i64) -> i64 { return x }\n#[neuro]\nfn cpu(x: i64) -> i64 { return x }",
    );
    let kernel = function(&program, "gpu_step");
    assert!(kernel.neuro_flags.gpu());
    assert!(!kernel.neuro_flags.gpu_persistent());
    let resident = function(&program, "gpu_resident");
    assert!(resident.neuro_flags.gpu());
    assert!(resident.neuro_flags.gpu_persistent());
    let cpu = function(&program, "cpu");
    assert!(cpu.neuro_flags.neuro());
    assert!(!cpu.neuro_flags.gpu());
}
