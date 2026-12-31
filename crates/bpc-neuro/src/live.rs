use crate::brain_model::{BrainModel, BrainShape};
use crate::code_tokenizer::CodeTokenizer;
use crate::deliberation::{DeliberationRequest, ErrorStats, deliberate};
use crate::neuromodulation::NeuromodState;
use crate::senses::{DeveloperTempo, FileWatcher, unix_millis};
use crate::spiking_attention::SpikingAttention;
use crate::workspace::GlobalWorkspace;
use crate::watchdog::{ThermalConfig, ThermalSample, check, evaluate};
use crate::Result;
use std::path::Path;
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct LiveConfig {
    pub cycles: usize,
    pub interval_ms: u64,
    pub pause_poll_ms: u64,
    pub thermal: ThermalConfig,
    pub repo_query: String,
    pub repo_batch: usize,
    pub repo_iterations: usize,
    pub auto_train: bool,
    pub auto_rounds: usize,
    pub auto_tasks: usize,
    pub auto_batch: usize,
    pub auto_iterations: usize,
    pub auto_samples: usize,
    pub auto_seed: u64,
    pub say: Vec<String>,
}

impl Default for LiveConfig {
    fn default() -> Self {
        Self {
            cycles: 1,
            interval_ms: 1000,
            pause_poll_ms: 250,
            thermal: ThermalConfig::default(),
            repo_query: "repo synth multi module task".to_owned(),
            repo_batch: 1,
            repo_iterations: 1,
            auto_train: false,
            auto_rounds: 1,
            auto_tasks: 128,
            auto_batch: 256,
            auto_iterations: 4,
            auto_samples: 1,
            auto_seed: 0x0011_5eed_1234_abcd,
            say: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct LiveReport {
    pub cycles: usize,
    pub paused_cycles: usize,
    pub rollback_cycles: usize,
    pub deliberations: usize,
    pub consolidations: usize,
    pub stdp_updates: usize,
    pub spontaneous: usize,
    pub last_goal: String,
    pub last_thought: String,
    pub repo_runs: usize,
    pub repo_task: String,
    pub repo_modules: usize,
    pub repo_passed: usize,
    pub repo_failed: usize,
    pub repo_elapsed_ms: u128,
    pub repo_vault_nodes: usize,
    pub repo_rollbacks: usize,
    pub repo_error: String,
    pub auto_rounds: usize,
    pub auto_tasks: usize,
    pub auto_passed: usize,
    pub auto_stdp_updates: usize,
    pub auto_weak: usize,
    pub auto_before_nn: usize,
    pub auto_after_nn: usize,
    pub auto_rollbacks: usize,
    pub auto_golden_updates: usize,
    pub auto_saved_weights: String,
    pub auto_error: String,
    pub night_replays: usize,
    pub night_conflicts: usize,
    pub night_weight_updates: usize,
    pub resource_preserve_cycles: usize,
    pub recovery_cycles: usize,
    pub spike_threads: usize,
    pub resonance_milli: i32,
    pub liquid_phase_milli: i32,
    pub last_voice: String,
    pub initiative_message: String,
    pub voice_error: String,
    pub autobiography: String,
    pub proactive_care_actions: usize,
    pub proactive_idle_streak: u32,
    pub last_care_target: String,
    pub body: crate::homeostasis::DigitalBody,
    pub phenomenal: crate::phenomenal::PhenomenalReport,
    pub digital_identity: crate::digital_identity::DigitalIdentity,
    pub mortality: crate::instance_mortality::InstanceMortality,
    pub stagnation_milli: i32,
}

const SLEEP_EVERY_CYCLES: usize = 60;

fn wait_for_resources(config: &LiveConfig, attention: &mut Option<SpikingAttention>) -> (ThermalSample, usize) {
    let mut paused = 0_usize;
    loop {
        let sample = crate::watchdog::sample_now();
        let decision = evaluate(&sample, &config.thermal);
        if !decision.pause_training {
            if attention.is_none() {
                *attention = SpikingAttention::new().ok();
            }
            return (sample, paused);
        }
        *attention = None;
        paused = paused.saturating_add(1);
        thread::sleep(Duration::from_millis(config.pause_poll_ms.max(10)));
    }
}

fn load_live_brain(root: &Path) -> Result<BrainModel> {
    if let Ok(brain) = BrainModel::load_for_root(root) {
        return Ok(brain);
    }
    BrainModel::new(BrainShape::new(256, 2)?)
}

pub fn run_live(root: &Path, config: &LiveConfig) -> Result<LiveReport> {
    let mut brain = load_live_brain(root)?;
    let tokenizer = CodeTokenizer::seeded();
    let mut neuromod = NeuromodState::new();
    let mut attention = SpikingAttention::new().ok();
    let mut workspace = GlobalWorkspace::new();
    workspace.set_thermal_config(config.thermal);
    let spike = crate::spike_runtime::SpikeRuntime::start(
        crate::spike_runtime::SpikeRuntimeConfig::default(),
    )
        .map_err(crate::NeuroError::Model)?;
    let mut watcher = FileWatcher::new();
    let mut tempo = DeveloperTempo::new();
    let (mut report, mut mortality) = (LiveReport::default(), crate::instance_mortality::MortalityTracker::new());
    let probe_target = "workspace/live_probe.rs";
    let probe_source = "pub fn live_probe(value: i64) -> i64 { value + 1 }";
    let summary =
        "live deliberation loop trains Rust branch: pub fn live_probe(value: i64) -> i64 { value + 1 }";
    let mut completed = 0_usize;
    let mut spoken = 0_usize;
    while config.cycles == 0 || completed < config.cycles {
        let (sample, paused) = wait_for_resources(config, &mut attention);
        report.paused_cycles = report.paused_cycles.saturating_add(paused);
        for _ in 0..paused.min(4) {
            workspace.signal_stop_threat();
            spike.stimulate_input(0.8);
        }
        workspace.set_thermal_sample(Some(sample.clone()));
        let events = watcher.snapshot(root);
        tempo.observe_all(&events);
        crate::live_bridge::sync_spike(&spike, &mut workspace, &mut report, !events.is_empty());
        if let Some(query) = config.say.get(spoken) {
            crate::live_bridge::speak_query(&spike, root, query, &mut report);
            spoken = spoken.saturating_add(1);
        }
        let mut cognitive = workspace.run_tick_with_senses(root, &events, &[], summary, false, &tempo);
        crate::live_care::observe_care(&mut workspace, &mut cognitive, &events, &sample, paused, &mut report);
        crate::live_care::observe_consciousness(&workspace, &cognitive, &mut mortality, root, unix_millis(), &mut report);
        report.autobiography.clone_from(&cognitive.autobiography);
        crate::live_bridge::speak_initiative(root, &cognitive, &mut report);
        cognitive.neuromod.sync_legacy(&mut neuromod);
        if cognitive.resource.flags.preserve_mode { report.resource_preserve_cycles = report.resource_preserve_cycles.saturating_add(1); }
        if let Some(thought) = &cognitive.spontaneous {
            report.spontaneous = report.spontaneous.saturating_add(1);
            report.last_thought.clone_from(&thought.text);
        }
        if events.is_empty() && completed.is_multiple_of(SLEEP_EVERY_CYCLES) {
            night_cycle(root, unix_millis(), &mut workspace, &mut brain, &mut report);
        }
        if cognitive.resource.flags.critical {
            report.recovery_cycles = report.recovery_cycles.saturating_add(1);
            completed = completed.saturating_add(1);
            report.cycles = completed;
            if config.cycles == 0 || completed < config.cycles {
                thread::sleep(Duration::from_millis(config.interval_ms));
            }
            continue;
        }
        crate::golden::save_golden(root, &brain)?;
        let baseline = crate::golden::control_metric(&brain, &tokenizer, &[probe_source]);
        let stats = ErrorStats {
            compiler_errors: 0,
            unresolved_tasks: 0,
            stdp_updates: u64::try_from(report.stdp_updates).unwrap_or(u64::MAX),
        };
        let outcome = deliberate(
            root,
            &mut brain,
            &tokenizer,
            Some(&sample),
            &stats,
            &mut neuromod,
            &DeliberationRequest {
                proposed_target: probe_target,
                proposed_source: probe_source,
                outcome_summary: summary,
                actual_reward_milli: 1800,
            },
        )?;
        let current = crate::golden::control_metric(&brain, &tokenizer, &[probe_source]);
        if crate::golden::rollback_if_degraded(root, &mut brain, baseline, current)? {
            report.rollback_cycles = report.rollback_cycles.saturating_add(1);
        }
        report.deliberations = report.deliberations.saturating_add(1);
        report.last_goal = outcome.goal.description;
        if let Some(consolidation) = outcome.consolidation {
            report.consolidations = report.consolidations.saturating_add(1);
            report.stdp_updates = report.stdp_updates.saturating_add(consolidation.stdp_updates);
        }
        brain.save_for_root(root)?;
        completed = completed.saturating_add(1);
        report.cycles = completed;
        if config.cycles == 0 || completed < config.cycles {
            thread::sleep(Duration::from_millis(config.interval_ms));
        }
    }
    crate::live_repo::run_repo_cycle(root, config, &mut report);
    if config.auto_train {
        run_auto_train_cycle(root, config, &mut report);
    }
    Ok(report)
}

fn night_cycle(
    root: &Path,
    now: u64,
    workspace: &mut GlobalWorkspace,
    brain: &mut BrainModel,
    report: &mut LiveReport,
) {
    let _ = workspace.sleep(root, now);
    workspace.rest_homeostasis(1);
    if let Ok(night) = workspace.night_replay(root, now) {
        report.night_replays = report.night_replays.saturating_add(1);
        report.night_conflicts = report.night_conflicts.saturating_add(night.conflicts);
        report.night_weight_updates = report
            .night_weight_updates
            .saturating_add(night.weight_updates);
        if let Ok(updated) = BrainModel::load_for_root(root) {
            *brain = updated;
        }
    }
}

fn run_auto_train_cycle(root: &Path, config: &LiveConfig, report: &mut LiveReport) {
    let auto = crate::auto_train::AutoTrainConfig {
        rounds: config.auto_rounds,
        tasks_per_round: config.auto_tasks,
        batch: config.auto_batch,
        iterations: config.auto_iterations,
        samples: config.auto_samples,
        seed: config.auto_seed,
        ..crate::auto_train::AutoTrainConfig::default()
    };
    match crate::auto_train::run_auto_train(root, &auto) {
        Ok(result) => {
            report.auto_rounds = result.rounds;
            report.auto_tasks = result.training_tasks;
            report.auto_passed = result.passed;
            report.auto_stdp_updates = result.stdp_updates;
            report.auto_weak = result.weak_classes.len();
            report.auto_before_nn = result.before_nn;
            report.auto_after_nn = result.after_nn;
            report.auto_rollbacks = result.rollbacks;
            report.auto_golden_updates = result.golden_updates;
            report.auto_saved_weights = result.saved_weights;
        }
        Err(error) => report.auto_error = error.to_string(),
    }
}

pub fn safety_status(root: &Path) -> String {
    let decision = check(&ThermalConfig::default());
    format!(
        "root={} watchdog_pause={} reason={}",
        root.display(),
        decision.pause_training,
        decision.reason
    )
}
