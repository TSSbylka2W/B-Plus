use crate::neuro_agent::AgentTask;
use crate::oracle_bplus_tests::bplus_test_block;
use crate::verify_pool_types::{
    VerifyDiagnostic, diagnostic_item, diagnostic_progress, partial_progress_milli,
};
use bpc_diagnostics::{ByteSpan, Diagnostic};
use bpc_parser::ast::{Block, FunctionItem, Item, ItemKind, Param, Program, TestItem, TypeExpr};
use bpc_services::{ProviderPlan, ProviderSpec};
use bpc_vm::VmServices;

fn convert(items: Vec<Diagnostic>, source_len: u32, syntax: bool) -> Vec<VerifyDiagnostic> {
    items
        .into_iter()
        .take(32)
        .map(|item| {
            let (start, end) = item
                .span()
                .map_or((0, source_len), |span| (span.start(), span.end()));
            diagnostic_item(item.id(), item.message(), start, end, syntax)
        })
        .collect()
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

fn build_test_program(
    program: &Program,
    path: &str,
    index: usize,
    test: &TestItem,
    plan: &ProviderPlan,
) -> Result<bpc_mir::MirProgram, Vec<Diagnostic>> {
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
    let resolution = bpc_resolver::resolve_program(&test_program, path)
        .map_err(|error| error.into_diagnostics())?;
    let checked = bpc_typecheck::check_program(&test_program, &resolution, path)
        .map_err(|error| error.into_diagnostics())?;
    let analysis =
        bpc_strict::check_strict_with_analysis(&test_program, &resolution, &checked, path)
            .map_err(|error| error.into_diagnostics())?;
    let hir = bpc_hir::lower_program_with_providers(
        &test_program,
        &resolution,
        &checked,
        path,
        analysis.proven_indices(),
        plan,
    )
    .map_err(|error| error.into_diagnostics())?;
    let bir = bpc_bir::lower_program(&hir, path).map_err(|error| error.into_diagnostics())?;
    bpc_mir::lower_program(&hir, &bir, path).map_err(|error| error.into_diagnostics())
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

fn run_test(
    program: &Program,
    path: &str,
    index: usize,
    test: &TestItem,
    plan: &ProviderPlan,
) -> Result<(), String> {
    let name = format!("__bplus_test_{index}");
    let mir = build_test_program(program, path, index, test, plan).map_err(|items| {
        items
            .iter()
            .map(|item| format!("[{}]: {}", item.id(), item.message()))
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    if test.properties.is_empty() {
        let services = VmServices::from_plan(plan);
        bpc_vm::run_function_with_services(&mir, &name, &[], &[], services)
            .map(|_| ())
            .map_err(|error| format!("runtime error: {error}"))
    } else {
        let _ = property_seed(plan, index);
        let services = VmServices::from_plan(plan);
        bpc_vm::run_function_with_services(&mir, &name, &[], &[], services)
            .map(|_| ())
            .map_err(|error| format!("runtime error: {error}"))
    }
}

fn assertion_pair(
    source: &str,
    path: &str,
    index: usize,
    instrumented: &str,
    plan: &ProviderPlan,
) -> Option<(i64, i64)> {
    let combined = format!("{source}\n{instrumented}\n");
    let program = bpc_parser::load_program_with_tests(&combined, path).ok()?;
    let test = program.tests().get(index)?;
    let mir = build_test_program(&program, path, index, test, plan).ok()?;
    let services = VmServices::from_plan(plan);
    let name = format!("__bplus_test_{index}");
    let (result, stdout) = bpc_vm::run_function_capture(&mir, &name, &[], &[], services);
    if result.is_err() {
        crate::oracle_bplus_assert::last_i64_pair(&stdout)
    } else {
        None
    }
}

fn enrich_assertion(
    source: &str,
    path: &str,
    index: usize,
    instrumented: Option<&str>,
    plan: &ProviderPlan,
    message: &str,
) -> String {
    let Some(block) = instrumented else {
        return message.to_owned();
    };
    let Some((left, right)) = assertion_pair(source, path, index, block, plan) else {
        return message.to_owned();
    };
    format!("{message}; left: {left} right: {right}")
}

fn assert_hints(tests: &str) -> String {
    let mut hints: Vec<String> = Vec::new();
    for line in tests.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("assert(") && !hints.iter().any(|item| item == trimmed) {
            hints.push(trimmed.chars().take(80).collect());
        }
        if hints.len() >= 2 {
            break;
        }
    }
    hints.join("; ")
}

pub fn verify_bplus_oracle(task: &AgentTask, source: &str) -> Vec<VerifyDiagnostic> {
    let base = crate::verify_bplus::verify_bplus(&task.target_file, source);
    if !base.is_empty() {
        return base;
    }
    let Some(tests) = bplus_test_block(task) else {
        let len = u32::try_from(source.len()).unwrap_or(u32::MAX);
        return vec![diagnostic_item(
            "E-ORACLE-TEST",
            "no explicit test and signature cannot be auto-tested",
            0,
            1.min(len),
            false,
        )];
    };
    let hints = assert_hints(&tests);
    let instrumented = crate::oracle_bplus_assert::instrument_assertions(&tests);
    let combined = format!("{source}\n{tests}\n");
    let path = task.target_file.as_str();
    let program = match bpc_parser::load_program_with_tests(&combined, path) {
        Ok(program) => program,
        Err(items) => {
            let len = u32::try_from(combined.len()).unwrap_or(u32::MAX);
            return convert(items, len, true);
        }
    };
    let list = program.tests();
    if list.is_empty() {
        let len = u32::try_from(combined.len()).unwrap_or(u32::MAX);
        return vec![diagnostic_item(
            "E-ORACLE-TEST",
            "no inline tests found",
            0,
            1.min(len),
            false,
        )];
    }
    let total = list.len();
    let mut passed = 0_usize;
    let mut failures: Vec<(String, String)> = Vec::new();
    let mut out = Vec::new();
    for (index, test) in list.iter().enumerate() {
        let plan = match ProviderPlan::from_names(&test.provided) {
            Ok(plan) => plan,
            Err(name) => {
                out.push(diagnostic_item(
                    "E-ORACLE-PROVIDER",
                    &format!("unknown provider `{name}` in test `{}`", test.name),
                    0,
                    1,
                    false,
                ));
                break;
            }
        };
        match run_test(&program, path, index, test, &plan) {
            Ok(()) => passed = passed.saturating_add(1),
            Err(message) => {
                let detail = if message.contains("assertion failed") {
                    enrich_assertion(
                        source,
                        path,
                        index,
                        instrumented.as_deref(),
                        &plan,
                        &message,
                    )
                } else {
                    message
                };
                failures.push((test.name.clone(), detail));
            }
        }
    }
    if !failures.is_empty() {
        let passed_u32 = u32::try_from(passed).unwrap_or(u32::MAX);
        let total_u32 = u32::try_from(total).unwrap_or(u32::MAX);
        let progress = partial_progress_milli(true, passed_u32, total_u32, false);
        for (name, message) in failures.iter().take(4) {
            let detail: String = message.chars().take(180).collect();
            let expected = if hints.is_empty() {
                String::new()
            } else {
                format!("; asserts: {hints}")
            };
            out.push(diagnostic_progress(
                "E-ORACLE-TEST",
                &format!(
                    "bplus test `{name}` failed: {detail} ({passed}/{total} passed){expected}"
                ),
                0,
                1,
                false,
                progress,
            ));
        }
    }
    out
}
