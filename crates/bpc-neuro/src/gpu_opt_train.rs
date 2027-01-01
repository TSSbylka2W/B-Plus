use crate::gpu_opt_harness::run_verified;
use crate::gpu_opt_hemisphere::{GpuKnobs, GpuOptHemisphere};
use crate::opt_twist::{OptTwistReport, OptTwistRun};
use crate::opt_twist_actions::OPT_TWIST_SAMPLES;
use crate::opt_twist_cycle::TwistRuntime;
use crate::opt_twist_hemisphere::Lcg;
use crate::opt_twist_log::{account, append_log};
use std::path::Path;

pub const GPU_TRAIN_SIZES: [usize; 4] = [4_096, 65_536, 262_144, 2_097_152];
const TRAIN_LR: f32 = 0.06;
const VALUE_LR: f32 = 0.02;
const TEMPERATURE: f32 = 1.0;
const REWARD_SCALE: f64 = 500.0;
const INPUT_MIX: u64 = 0x9e37_79b9_7f4a_7c15;
const SIZE_MIX: u64 = 0xbf58_476d_1ce4_e5b9;
const SEED_TAG: u64 = 0x4750_5554_5241_494e;
const EXTRA_TRIALS: usize = 2;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TrainTarget {
    #[default]
    Cpu,
    Gpu,
    Hybrid,
}

impl TrainTarget {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "cpu" => Some(Self::Cpu),
            "gpu" => Some(Self::Gpu),
            "hybrid" => Some(Self::Hybrid),
            _ => None,
        }
    }

    pub fn includes_gpu(self) -> bool {
        matches!(self, Self::Gpu | Self::Hybrid)
    }
}

struct Trial {
    name: String,
    size: usize,
    salt: usize,
}

struct MeasureError {
    detail: String,
    unavailable: bool,
}

fn input_word(index: usize, cycle: usize) -> u32 {
    let i = u32::try_from(index).unwrap_or(u32::MAX);
    let c = u32::try_from(cycle).unwrap_or(0);
    i.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) ^ c.wrapping_mul(2_654_435_761)
}

fn make_input(size: usize, cycle: usize) -> Vec<u32> {
    (0..size).map(|index| input_word(index, cycle)).collect()
}

fn size_slot(cycle: usize, index: usize) -> usize {
    let count = GPU_TRAIN_SIZES.len().max(1);
    (cycle.saturating_add(index)) % count
}

fn plan_trials(cycle: usize) -> Vec<Trial> {
    let mut trials = Vec::new();
    for (index, (name, _)) in OPT_TWIST_SAMPLES.iter().enumerate() {
        let slot = size_slot(cycle, index);
        let size = GPU_TRAIN_SIZES.get(slot).copied().unwrap_or(2_048);
        trials.push(Trial {
            name: (*name).to_owned(),
            size,
            salt: index,
        });
    }
    let base = OPT_TWIST_SAMPLES.len();
    for extra in 0..EXTRA_TRIALS {
        let index = base.saturating_add(extra);
        let slot = size_slot(cycle, index);
        let size = GPU_TRAIN_SIZES.get(slot).copied().unwrap_or(2_048);
        let name = if extra == 0 {
            format!("gpu_synth_{cycle}")
        } else {
            format!("gpu_duel_{cycle}")
        };
        trials.push(Trial {
            name,
            size,
            salt: index,
        });
    }
    trials
}

fn trial_features(size: usize, cycle: usize, salt: usize) -> Vec<f32> {
    let capped = u16::try_from(size.min(65_535)).unwrap_or(65_535);
    let scale = f32::from(capped) / 16_384.0;
    let phase = f32::from(u16::try_from(cycle % 1_024).unwrap_or(0)) / 1_024.0;
    let salt_f = f32::from(u16::try_from(salt % 64).unwrap_or(0)) / 64.0;
    vec![scale, scale.sqrt(), 1.0 - scale, phase, salt_f]
}

fn train_seed(cycle: usize, size: usize) -> u64 {
    let c = u64::try_from(cycle).unwrap_or(0);
    let s = u64::try_from(size).unwrap_or(0);
    c.wrapping_mul(INPUT_MIX) ^ s.wrapping_mul(SIZE_MIX) ^ SEED_TAG
}

fn reward_delta(candidate_ms: f64, reference_ms: f64) -> i64 {
    if !candidate_ms.is_finite()
        || !reference_ms.is_finite()
        || candidate_ms <= 0.0
        || reference_ms <= 0.0
    {
        return 0;
    }
    let relative = (reference_ms - candidate_ms) / reference_ms;
    let scaled = (relative * REWARD_SCALE).clamp(-3_000.0, 3_000.0);
    format!("{scaled:.0}").parse::<i64>().unwrap_or(0)
}

fn measure(
    input: &[u32],
    knobs: GpuKnobs,
    report: &mut OptTwistReport,
) -> Result<f64, MeasureError> {
    report.gpu_runs = report.gpu_runs.saturating_add(1);
    match run_verified(input, knobs) {
        Ok(result) => {
            report.gpu_verified = report.gpu_verified.saturating_add(1);
            Ok(result.elapsed_ms)
        }
        Err(error) => {
            let detail = error.to_string();
            let unavailable = detail.contains("unavailable") || detail.contains("unsupported");
            Err(MeasureError {
                detail,
                unavailable,
            })
        }
    }
}

fn ablation(knobs: GpuKnobs, shared: bool, coalesce: bool) -> GpuKnobs {
    GpuKnobs {
        use_shared_mem: shared,
        coalesce_soa: coalesce,
        ..knobs
    }
}

fn knobs_detail(knobs: GpuKnobs, gpu_ms: f64, extra: &str) -> String {
    format!(
        "wg={} shared={} coalesce={} gpu_unroll={} gpu_ms={gpu_ms:.4}{extra}",
        knobs.workgroup_size, knobs.use_shared_mem, knobs.coalesce_soa, knobs.gpu_unroll
    )
}

fn gpu_entry(
    cycle: usize,
    sample: &str,
    knobs: GpuKnobs,
    status: &str,
    reward: i64,
    detail: String,
) -> OptTwistRun {
    OptTwistRun {
        cycle,
        sample: sample.to_owned(),
        action: format!(
            "gpu wg={} shared={} coalesce={} gpu_unroll={}",
            knobs.workgroup_size, knobs.use_shared_mem, knobs.coalesce_soa, knobs.gpu_unroll
        ),
        status: status.to_owned(),
        reward,
        detail,
        ..OptTwistRun::default()
    }
}

fn fail_trial(
    report: &mut OptTwistReport,
    log_path: &Path,
    cycle: usize,
    trial: &Trial,
    knobs: GpuKnobs,
    error: &MeasureError,
) {
    if error.unavailable {
        report.gpu_unavailable = true;
    }
    let detail = format!("{} error={}", knobs_detail(knobs, 0.0, ""), error.detail);
    let entry = gpu_entry(cycle, &trial.name, knobs, "fail", 0, detail);
    append_log(log_path, &entry);
    account(report, entry);
}

fn run_trial(
    hemisphere: &mut GpuOptHemisphere,
    report: &mut OptTwistReport,
    log_path: &Path,
    cycle: usize,
    trial: &Trial,
) {
    let seed_cycle = cycle.saturating_add(trial.salt);
    let input = make_input(trial.size, seed_cycle);
    let features = trial_features(trial.size, cycle, trial.salt);
    let salt = u64::try_from(trial.salt).unwrap_or(0);
    let mut rng = Lcg::new(train_seed(seed_cycle, trial.size) ^ salt);
    let decision = hemisphere.sample(&features, TEMPERATURE, &mut rng);
    let knobs = decision.knobs();
    let candidate_ms = match measure(&input, knobs, report) {
        Ok(value) => value,
        Err(error) => {
            fail_trial(report, log_path, cycle, trial, knobs, &error);
            return;
        }
    };
    if report.gpu_best_ms <= 0.0 || candidate_ms < report.gpu_best_ms {
        report.gpu_best_ms = candidate_ms;
    }
    let mut reward = 0_i64;
    let mut baseline_ms = 0.0_f64;
    let baseline = GpuKnobs::from_choices(&[0, 0, 0, 0]);
    if knobs != baseline
        && let Ok(value) = measure(&input, baseline, report)
    {
        baseline_ms = value;
        reward = reward.saturating_add(reward_delta(candidate_ms, baseline_ms));
    }
    let mut shared_ref_ms = 0.0_f64;
    if knobs.use_shared_mem
        && let Ok(value) = measure(&input, ablation(knobs, false, knobs.coalesce_soa), report)
    {
        shared_ref_ms = value;
        let delta = reward_delta(candidate_ms, shared_ref_ms);
        if delta > 0 {
            report.gpu_shared_wins = report.gpu_shared_wins.saturating_add(1);
        }
        reward = reward.saturating_add(delta);
    }
    let mut coalesce_ref_ms = 0.0_f64;
    if knobs.coalesce_soa
        && let Ok(value) = measure(&input, ablation(knobs, knobs.use_shared_mem, false), report)
    {
        coalesce_ref_ms = value;
        let delta = reward_delta(candidate_ms, coalesce_ref_ms);
        if delta > 0 {
            report.gpu_coalesce_wins = report.gpu_coalesce_wins.saturating_add(1);
        }
        reward = reward.saturating_add(delta);
    }
    hemisphere.update_value(&decision, reward, VALUE_LR);
    hemisphere.reward_update(&decision, reward, TRAIN_LR);
    if reward != 0 {
        report.gpu_updates = report.gpu_updates.saturating_add(1);
    }
    report.gpu_steps = hemisphere.steps();
    let extra = format!(
        " baseline_ms={baseline_ms:.4} shared_ref_ms={shared_ref_ms:.4} coalesce_ref_ms={coalesce_ref_ms:.4}"
    );
    let detail = knobs_detail(knobs, candidate_ms, &extra);
    let entry = gpu_entry(cycle, &trial.name, knobs, "ok", reward, detail);
    append_log(log_path, &entry);
    account(report, entry);
}

pub fn run_gpu_cycle(runtime: &mut TwistRuntime<'_>) {
    if runtime.report.gpu_unavailable {
        return;
    }
    let cycle = runtime.cycle;
    let log_path = runtime.log_path;
    let trials = plan_trials(cycle);
    let TwistRuntime { gpu, report, .. } = runtime;
    let Some(gpu) = gpu.as_deref_mut() else {
        return;
    };
    let report = &mut **report;
    for trial in &trials {
        if report.gpu_unavailable {
            break;
        }
        run_trial(gpu, report, log_path, cycle, trial);
    }
    report.gpu_steps = gpu.steps();
}
