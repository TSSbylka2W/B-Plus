use crate::opt_twist::OptTwistRun;
use crate::opt_twist_cost::program_cost;
use crate::opt_twist_hemisphere::OptHemisphere;
use crate::opt_twist_llvm::{LlvmOracle, protection_mask};
use crate::opt_twist_native::{NativeCache, speedup_permille};
use crate::opt_twist_policy::OptTwistAction;
use bpc_diagnostics::Diagnostic;
use bpc_mir::{MirProgram, OptimizeOptions};

const VALUE_WARMUP_STEPS: u64 = 12;
const VALUE_SKIP_START: f32 = -120.0;
const VALUE_SKIP_GOAL: f32 = 50.0;
const VALUE_RAMP_STEPS: f32 = 600.0;
const CONFIDENT_ERROR: f32 = 30.0;
const CONFIDENT_SAMPLES: f32 = 8.0;
const CONFIDENCE_SPAN: f32 = 60.0;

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

pub fn reference_failure(cycle: usize, sample: &str, detail: &str) -> OptTwistRun {
    let mut entry = lower_failure(cycle, sample, detail);
    "llvm_ref_fail".clone_into(&mut entry.status);
    entry
}

pub fn evaluate_duel(
    cycle: usize,
    sample: &str,
    original: &MirProgram,
    action: &OptTwistAction,
    llvm: &mut LlvmOracle,
    reference_cycles: u64,
    reference_output: &str,
) -> OptTwistRun {
    let file = format!("neuro_opt_twist_{sample}_duel.bplus");
    let before = instruction_count(original);
    let before_cost = program_cost(original);
    let mut optimized = original.clone();
    let options = action.options;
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
    let mask = protection_mask(&optimized, options);
    match llvm.measure_program(&optimized, mask, sample) {
        Ok((cycles, output)) => {
            if output.trim() != reference_output.trim() {
                let detail = format!("cand={output} ref={reference_output}");
                return fail(&base, "duel_output_mismatch", &detail);
            }
            OptTwistRun {
                cycle,
                sample: sample.to_owned(),
                action: action.name.clone(),
                status: "ok".to_owned(),
                before,
                after,
                before_cost,
                after_cost,
                before_cycles: reference_cycles,
                after_cycles: cycles,
                reward: speedup_permille(reference_cycles, cycles),
                cached: false,
                detail: "duel=llvm".to_owned(),
            }
        }
        Err(detail) => fail(&base, "llvm_fail", &detail),
    }
}

fn dynamic_threshold(hemisphere: &OptHemisphere, bucket: usize) -> f32 {
    let capped = hemisphere.steps().min(u64::from(u16::MAX));
    let step = f32::from(u16::try_from(capped).unwrap_or(u16::MAX));
    let progress = (step / VALUE_RAMP_STEPS).clamp(0.0, 1.0);
    let base = (VALUE_SKIP_GOAL - VALUE_SKIP_START).mul_add(progress, VALUE_SKIP_START);
    if hemisphere.bucket_samples(bucket) < CONFIDENT_SAMPLES {
        return base;
    }
    let confidence = (CONFIDENT_ERROR - hemisphere.bucket_error(bucket))
        .clamp(-CONFIDENCE_SPAN, CONFIDENCE_SPAN);
    base + confidence
}

fn value_skip_needed(
    hemisphere: &OptHemisphere,
    action: &OptTwistAction,
    bucket: usize,
) -> Option<f32> {
    if !action.sampled || hemisphere.steps() < VALUE_WARMUP_STEPS {
        return None;
    }
    let predicted = hemisphere.value(&action.decision);
    if predicted < dynamic_threshold(hemisphere, bucket) {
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
    bucket: usize,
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
    if let Some(predicted) = value_skip_needed(hemisphere, action, bucket) {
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
