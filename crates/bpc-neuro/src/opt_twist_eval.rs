use crate::opt_twist_cost::program_cost;
use crate::opt_twist_hemisphere::OptHemisphere;
use crate::opt_twist_native::{NativeCache, speedup_permille};
use crate::opt_twist_policy::OptTwistAction;
use crate::opt_twist::OptTwistRun;
use bpc_diagnostics::Diagnostic;
use bpc_mir::{MirProgram, OptimizeOptions};

const VALUE_WARMUP_STEPS: u64 = 12;
const VALUE_SKIP_THRESHOLD: f32 = -120.0;

struct RunBase<'a> {
    cycle: usize,
    action: &'a str,
    sample: &'a str,
    before: usize,
    after: usize,
    before_cost: u64,
    after_cost: u64,
}

fn diagnostics_text(items: &[Diagnostic]) -> String {
    items.first().map_or_else(
        || "unknown diagnostic".to_owned(),
        |item| format!("{}: {}", item.id(), item.message()),
    )
}

pub fn lower_unoptimized(source: &str, file: &str) -> Result<MirProgram, String> {
    let parsed = bpc_parser::load_program(source, file).map_err(|items| diagnostics_text(&items))?;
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

fn instruction_count(program: &MirProgram) -> usize {
    program
        .functions
        .iter()
        .flat_map(|function| function.blocks.iter())
        .map(|block| block.instrs.len())
        .fold(0_usize, usize::saturating_add)
}

fn sanitize(text: &str) -> String {
    text.chars()
        .map(|symbol| match symbol {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .take(160)
        .collect()
}

fn semantic_gate(original: &MirProgram, optimized: &MirProgram) -> Result<(), String> {
    let before = bpc_vm::run_program(original).map_err(|error| format!("vm_before: {error}"))?;
    let after = bpc_vm::run_program(optimized).map_err(|error| format!("vm_after: {error}"))?;
    if before.stdout == after.stdout {
        return Ok(());
    }
    let left = sanitize(&String::from_utf8_lossy(&before.stdout));
    let right = sanitize(&String::from_utf8_lossy(&after.stdout));
    Err(format!("stdout_mismatch before={left} after={right}"))
}

fn fail(base: &RunBase<'_>, status: &str, detail: &str) -> OptTwistRun {
    OptTwistRun {
        cycle: base.cycle,
        sample: base.sample.to_owned(),
        action: base.action.to_owned(),
        status: status.to_owned(),
        before: base.before,
        after: base.after,
        before_cost: base.before_cost,
        after_cost: base.after_cost,
        before_cycles: 0,
        after_cycles: 0,
        reward: 0,
        cached: false,
        detail: sanitize(detail),
    }
}

pub fn lower_failure(cycle: usize, sample: &str, detail: &str) -> OptTwistRun {
    OptTwistRun {
        cycle,
        sample: sample.to_owned(),
        action: "none".to_owned(),
        status: "lower_fail".to_owned(),
        before: 0,
        after: 0,
        before_cost: 0,
        after_cost: 0,
        before_cycles: 0,
        after_cycles: 0,
        reward: 0,
        cached: false,
        detail: sanitize(detail),
    }
}

fn value_skip_needed(hemisphere: &OptHemisphere, action: &OptTwistAction) -> Option<f32> {
    if !action.sampled || hemisphere.steps() < VALUE_WARMUP_STEPS {
        return None;
    }
    let predicted = hemisphere.value(&action.decision);
    if predicted < VALUE_SKIP_THRESHOLD {
        Some(predicted)
    } else {
        None
    }
}

pub fn evaluate(
    cycle: usize,
    sample: &str,
    original: &MirProgram,
    action: &OptTwistAction,
    cache: &mut NativeCache,
    hemisphere: &OptHemisphere,
) -> OptTwistRun {
    let file = format!("neuro_opt_twist_{sample}.bplus");
    let before = instruction_count(original);
    let before_cost = program_cost(original);
    let mut optimized = original.clone();
    let options: OptimizeOptions = action.options;
    bpc_mir::optimize_program_with_options(&mut optimized, &options);
    let after = instruction_count(&optimized);
    let after_cost = program_cost(&optimized);
    let base = RunBase {
        cycle,
        action: &action.name,
        sample,
        before,
        after,
        before_cost,
        after_cost,
    };
    if let Err(error) = bpc_mir::verify_program(&optimized, &file) {
        return fail(&base, "verify_fail", &diagnostics_text(error.diagnostics()));
    }
    if let Err(detail) = semantic_gate(original, &optimized) {
        return fail(&base, "semantic_fail", &detail);
    }
    if let Some(predicted) = value_skip_needed(hemisphere, action) {
        return fail(&base, "value_skip", &format!("pred={predicted:.0}"));
    }
    let before_cycles = match cache.baseline(sample, original) {
        Ok(value) => value,
        Err(detail) => return fail(&base, "native_base_fail", &detail),
    };
    let (result, cached) = cache.candidate(sample, &optimized);
    let after_cycles = match result {
        Ok(value) => value,
        Err(detail) => return fail(&base, "native_fail", &detail),
    };
    OptTwistRun {
        cycle,
        sample: sample.to_owned(),
        action: action.name.clone(),
        status: "ok".to_owned(),
        before,
        after,
        before_cost,
        after_cost,
        before_cycles,
        after_cycles,
        reward: speedup_permille(before_cycles, after_cycles),
        cached,
        detail: String::new(),
    }
}
