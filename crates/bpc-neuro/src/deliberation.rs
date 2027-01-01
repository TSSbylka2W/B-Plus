use crate::Result;
use crate::brain_model::BrainModel;
use crate::code_tokenizer::CodeTokenizer;
use crate::neuromodulation::NeuromodState;
use crate::watchdog::ThermalSample;
use bpc_vault::{Node, build_vault, default_index_path, load_index, write_index_file};
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct ErrorStats {
    pub compiler_errors: usize,
    pub unresolved_tasks: usize,
    pub stdp_updates: u64,
}

#[derive(Clone, Debug, Default)]
pub struct HomeostasisReport {
    pub neurons: usize,
    pub layers: usize,
    pub weight_checksum: u64,
    pub weight_energy: u64,
    pub gpu_temp_c: Option<f32>,
    pub cpu_load_percent: f32,
    pub ram_used_mb: Option<u64>,
    pub compiler_errors: usize,
    pub unresolved_tasks: usize,
    pub stdp_updates: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GoalKind {
    FixUnresolved,
    ReduceErrors,
    Explore,
    Consolidate,
    Optimize,
}

#[derive(Clone, Debug)]
pub struct DeliberationGoal {
    pub kind: GoalKind,
    pub description: String,
    pub priority: i32,
    pub target: String,
    pub expected_reward_milli: i32,
}

#[derive(Clone, Debug, Default)]
pub struct ForwardModelReport {
    pub accepted: bool,
    pub target: String,
    pub affected_modules: Vec<String>,
    pub affected_tests: Vec<String>,
    pub reason: String,
}

#[derive(Clone, Debug, Default)]
pub struct ConsolidationReport {
    pub memory_node_id: String,
    pub stdp_updates: usize,
    pub vault_saved: bool,
}

#[derive(Clone, Debug)]
pub struct DeliberationOutcome {
    pub homeostasis: HomeostasisReport,
    pub goal: DeliberationGoal,
    pub forward: ForwardModelReport,
    pub consolidation: Option<ConsolidationReport>,
}

fn weight_checksum(weights: &[i8]) -> u64 {
    let mut hash = 14_695_981_039_346_656_037_u64;
    for &weight in weights {
        hash ^= u64::from(weight.cast_unsigned());
        hash = hash.wrapping_mul(1_099_511_628_211);
    }
    hash
}

fn weight_energy(weights: &[i8]) -> u64 {
    weights
        .iter()
        .map(|value| u64::from(value.unsigned_abs()))
        .sum()
}

pub fn ram_used_mb() -> Option<u64> {
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "$o=Get-CimInstance Win32_OperatingSystem; [math]::Round(($o.TotalVisibleMemorySize-$o.FreePhysicalMemory)/1024)",
        ])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim().parse::<u64>().ok()
}

pub fn monitor(
    brain: &BrainModel,
    sample: Option<&ThermalSample>,
    stats: &ErrorStats,
    ram_used_mb: Option<u64>,
) -> HomeostasisReport {
    HomeostasisReport {
        neurons: brain.shape.neurons,
        layers: brain.shape.layers,
        weight_checksum: weight_checksum(&brain.weights),
        weight_energy: weight_energy(&brain.weights),
        gpu_temp_c: sample.and_then(|value| value.gpu_temp_c),
        cpu_load_percent: sample.map_or(0.0, |value| value.cpu_load_percent),
        ram_used_mb,
        compiler_errors: stats.compiler_errors,
        unresolved_tasks: stats.unresolved_tasks,
        stdp_updates: stats.stdp_updates,
    }
}

pub fn generate_goal(report: &HomeostasisReport, neuromod: &NeuromodState) -> DeliberationGoal {
    if report.unresolved_tasks > 0 {
        return DeliberationGoal {
            kind: GoalKind::FixUnresolved,
            description: format!("resolve {} unresolved tasks", report.unresolved_tasks),
            priority: 100_i32
                .saturating_add(i32::try_from(report.unresolved_tasks.min(99)).unwrap_or(0)),
            target: "crates/bpc-neuro/src".to_owned(),
            expected_reward_milli: 2000,
        };
    }
    if report.compiler_errors > 0 {
        return DeliberationGoal {
            kind: GoalKind::ReduceErrors,
            description: format!("reduce {} compiler errors", report.compiler_errors),
            priority: 90,
            target: "crates/bpc-neuro/src".to_owned(),
            expected_reward_milli: 2000,
        };
    }
    if neuromod.curiosity >= 0.25 {
        return DeliberationGoal {
            kind: GoalKind::Explore,
            description: format!(
                "explore unfamiliar structure at temperature {:.2}",
                neuromod.search_temperature
            ),
            priority: 70,
            target: "crates/bpc-vault/src".to_owned(),
            expected_reward_milli: 1800,
        };
    }
    if report.gpu_temp_c.is_some_and(|temp| temp >= 78.0) {
        return DeliberationGoal {
            kind: GoalKind::Consolidate,
            description: "thermal pressure: consolidate memory without training".to_owned(),
            priority: 80,
            target: "crates/bpc-vault/src/root.rs".to_owned(),
            expected_reward_milli: 1500,
        };
    }
    DeliberationGoal {
        kind: GoalKind::Consolidate,
        description: "consolidate vault memory and replay STDP".to_owned(),
        priority: 50,
        target: "crates/bpc-neuro/src".to_owned(),
        expected_reward_milli: 1600,
    }
}

fn predict_modules(target: &str) -> Vec<String> {
    let normalized = target.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();
    let mut modules = Vec::new();
    if let Some(position) = parts.iter().position(|part| *part == "crates")
        && let Some(crate_name) = parts.get(position + 1)
        && !crate_name.is_empty()
    {
        modules.push((*crate_name).to_owned());
    }
    if let Some(file) = parts.last() {
        modules.push(format!(
            "{}::{}",
            modules
                .first()
                .cloned()
                .unwrap_or_else(|| "workspace".to_owned()),
            file.trim_end_matches(".rs").trim_end_matches(".bplus")
        ));
    }
    if modules.is_empty() {
        modules.push("workspace".to_owned());
    }
    modules
}

fn predict_tests(target: &str, modules: &[String]) -> Vec<String> {
    let normalized = target.replace('\\', "/");
    let mut tests = Vec::new();
    let extension = Path::new(&normalized)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if extension.eq_ignore_ascii_case("rs") || extension.eq_ignore_ascii_case("bplus") {
        tests.push("bpc-neuro::phase2".to_owned());
    }
    for module in modules.iter().take(1) {
        if module.contains("bpc-") {
            tests.push(format!("cargo test -p {module}"));
        }
    }
    tests.push("cargo test --workspace".to_owned());
    tests
}

pub fn forward_model(root: &Path, target: &str, proposed_source: &str) -> ForwardModelReport {
    let path = crate::safety_guard::resolve_target(root, target);
    if let Err(reason) = crate::safety_guard::validate_patch(root, &path, proposed_source) {
        return ForwardModelReport {
            accepted: false,
            target: target.to_owned(),
            affected_modules: Vec::new(),
            affected_tests: Vec::new(),
            reason,
        };
    }
    let modules = predict_modules(target);
    let tests = predict_tests(target, &modules);
    ForwardModelReport {
        accepted: true,
        target: target.to_owned(),
        affected_modules: modules,
        affected_tests: tests,
        reason: "patch passes safety forward model".to_owned(),
    }
}

pub fn consolidate(
    root: &Path,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    goal: &DeliberationGoal,
    outcome_summary: &str,
    reward_milli: i32,
) -> Result<ConsolidationReport> {
    let updates = crate::phase2_evolve_reinforce::reinforce_partial(
        brain,
        tokenizer,
        outcome_summary,
        reward_milli,
    );
    let mut vault = load_index(root).unwrap_or_else(|_| build_vault(root));
    if vault.root().is_none() {
        vault.ensure_root();
    }
    let stamp = bpc_vault::unix_now();
    let id = format!("mem-replay-{}-{}", stamp, goal.kind as u8);
    let body: String = format!(
        "goal={:?} target={} reward={} updates={} summary={}",
        goal.kind,
        goal.target,
        reward_milli,
        updates,
        outcome_summary.chars().take(600).collect::<String>()
    );
    let node = Node::new(
        &id,
        7,
        &format!("Deliberation replay: {:?}", goal.kind),
        &["memory", "mem7d", "replay", "deliberation"],
        &body,
    );
    let inserted = vault.insert(node);
    let path = default_index_path(root);
    let vault_saved = write_index_file(&path, &vault.to_bytes()).is_ok();
    let memory_node_id = if inserted { id } else { String::new() };
    Ok(ConsolidationReport {
        memory_node_id,
        stdp_updates: updates,
        vault_saved,
    })
}

pub struct DeliberationRequest<'a> {
    pub proposed_target: &'a str,
    pub proposed_source: &'a str,
    pub outcome_summary: &'a str,
    pub actual_reward_milli: i32,
}

pub fn deliberate(
    root: &Path,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    sample: Option<&ThermalSample>,
    stats: &ErrorStats,
    neuromod: &mut NeuromodState,
    request: &DeliberationRequest<'_>,
) -> Result<DeliberationOutcome> {
    let homeostasis = monitor(brain, sample, stats, ram_used_mb());
    neuromod.observe_curiosity(0.5, stats.compiler_errors > 0);
    let goal = generate_goal(&homeostasis, neuromod);
    neuromod.observe_reward(goal.expected_reward_milli, request.actual_reward_milli);
    let forward = forward_model(root, request.proposed_target, request.proposed_source);
    let consolidation = if forward.accepted && neuromod.gate_stdp() {
        Some(consolidate(
            root,
            brain,
            tokenizer,
            &goal,
            request.outcome_summary,
            request.actual_reward_milli,
        )?)
    } else {
        None
    };
    Ok(DeliberationOutcome {
        homeostasis,
        goal,
        forward,
        consolidation,
    })
}
