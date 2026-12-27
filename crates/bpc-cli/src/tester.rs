use crate::error::CliError;
use crate::pipeline;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, FunctionItem, Item, ItemKind, Param, Program, TestItem, TypeExpr};
use bpc_services::{ProviderPlan, ProviderSpec};
use bpc_vm::VmServices;

#[path = "tester_property.rs"]
mod property;

const PROPERTY_TRIALS: usize = 64;

pub fn run(path: &str) -> Result<u8, CliError> {
    let program = pipeline::with_source(path, bpc_parser::load_program_with_tests)?;
    let tests: Vec<TestItem> = program.tests().to_vec();
    if tests.is_empty() {
        return Err(CliError::Runtime("no inline tests found".to_owned()));
    }
    let mut failures = 0_usize;
    for (index, test) in tests.iter().enumerate() {
        let plan = match ProviderPlan::from_names(&test.provided) {
            Ok(plan) => plan,
            Err(name) => {
                return Err(CliError::Runtime(format!(
                    "unknown provider `{name}` in test `{}`",
                    test.name
                )));
            }
        };
        match run_test(&program, path, index, test, &plan) {
            Ok(()) => {
                let line = format!("test {} ... ok\n", test.name);
                crate::native::write_stdout(line.as_bytes())?;
            }
            Err(message) => {
                failures += 1;
                let line = format!("test {} ... FAILED\n  {message}\n", test.name);
                crate::native::write_stdout(line.as_bytes())?;
            }
        }
    }
    if failures > 0 {
        return Err(CliError::Runtime(format!(
            "inline tests failed: {failures} failed"
        )));
    }
    Ok(0)
}

fn run_test(
    program: &Program,
    path: &str,
    index: usize,
    test: &TestItem,
    plan: &ProviderPlan,
) -> Result<(), String> {
    let name = format!("__bplus_test_{index}");
    let mir = build_test_program(program, path, index, test, plan)?;
    if test.properties.is_empty() {
        let services = VmServices::from_plan(plan);
        let output = bpc_vm::run_function_with_services(&mir, &name, &[], &[], services)
            .map_err(|error| format!("runtime error: {error}"))?;
        if output.stdout.is_empty() {
            return Ok(());
        }
        return Ok(());
    }
    let bounds = property::bounds(&test.properties)?;
    let seed = property_seed(plan, index);
    let mut rng = bpc_services::FixedRng::new(seed);
    for trial in 0..PROPERTY_TRIALS {
        let values = property::generate(&mut rng, &bounds, trial);
        if let Err(error) = run_case(&mir, &name, &values, plan) {
            let shrunk = property::shrink(&bounds, values, |candidate| {
                run_case(&mir, &name, candidate, plan).is_err()
            });
            let report = property::describe(&test.properties, &shrunk);
            return Err(format!(
                "property failed after {trial} case(s): counterexample {report}: {error}"
            ));
        }
    }
    Ok(())
}

fn run_case(
    mir: &bpc_mir::MirProgram,
    name: &str,
    values: &[i64],
    plan: &ProviderPlan,
) -> Result<(), String> {
    let args: Vec<u64> = values.iter().map(|value| value.cast_unsigned()).collect();
    let services = VmServices::from_plan(plan);
    bpc_vm::run_function_with_services(mir, name, &args, &[], services)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn property_seed(plan: &ProviderPlan, index: usize) -> u64 {
    let slot = u64::try_from(index).unwrap_or(0);
    plan.specs()
        .iter()
        .find_map(|spec| match spec {
            ProviderSpec::RandomFixed(seed) => Some(*seed),
            _ => None,
        })
        .map_or_else(
            || 0xA5A5_5A5A_1234_5678_u64.wrapping_add(slot),
            |seed| seed.wrapping_add(slot),
        )
}

fn build_test_program(
    program: &Program,
    path: &str,
    index: usize,
    test: &TestItem,
    plan: &ProviderPlan,
) -> Result<bpc_mir::MirProgram, String> {
    let mut counter = 0_u32;
    let mut items: Vec<Item> = program
        .items()
        .iter()
        .filter(
            |item| !matches!(&item.kind, ItemKind::Function(function) if function.name == "main"),
        )
        .cloned()
        .collect();
    let name = format!("__bplus_test_{index}");
    items.push(function_item(
        &name,
        test.body.clone(),
        test.properties.clone(),
        &mut counter,
    ));
    let test_program = Program::new(items)
        .with_tests(vec![test.clone()])
        .with_forbid_unsafe(program.forbid_unsafe());
    pipeline::lower_parsed_with_providers(&test_program, path, plan).map_err(|diagnostics| {
        diagnostics
            .iter()
            .map(|item| format!("[{}]: {}", item.id(), item.message()))
            .collect::<Vec<_>>()
            .join("; ")
    })
}

fn next_span(counter: &mut u32) -> ByteSpan {
    let start = *counter;
    *counter = counter.saturating_add(2);
    ByteSpan::saturating_new(start, start.saturating_add(1))
}

fn function_item(name: &str, body: Block, params: Vec<Param>, counter: &mut u32) -> Item {
    Item {
        kind: ItemKind::Function(FunctionItem {
            name: name.to_owned(),
            type_params: Vec::new(),
            const_params: Vec::new(),
            bounds: Vec::new(),
            exported: false,
            public: false,
            attributes: Vec::new(),
            params,
            return_type: TypeExpr::Named("void".to_owned()),
            clauses: Vec::new(),
            body,
        }),
        span: next_span(counter),
    }
}
