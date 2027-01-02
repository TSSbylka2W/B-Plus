#![allow(dead_code)]
mod bench_brain;
mod bplus;
mod grpo_support;

use bpc_neuro::bplus_primitives::primitive_tasks;
use bpc_neuro::brain_model::{BrainModel, shared_brain_path};
use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::distill_data::prompt_text;
use bpc_neuro::neuro_agent::{AgentTask, run_agent_task_react};
use grpo_support::{replay, rust_pool};
use std::collections::HashMap;
use std::fs;
use std::time::Instant;

type TaskBuilder = fn(u64) -> (AgentTask, String);

fn env_usize(name: &str, fallback: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(fallback)
}

fn env_u64(name: &str, fallback: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(fallback)
}

fn trace_value(line: &str, marker: &str) -> Option<i64> {
    let start = line.find(marker)?;
    let tail = line.get(start.saturating_add(marker.len())..)?;
    let raw: String = tail
        .chars()
        .take_while(|character| character.is_ascii_digit() || *character == '-')
        .collect();
    raw.parse::<i64>().ok()
}

fn collect_grpo(trace: &[String]) -> (usize, usize, i64, usize) {
    let mut updates = 0_usize;
    let mut ops = 0_usize;
    let mut reward_sum = 0_i64;
    let mut groups = 0_usize;
    for line in trace {
        if !line.starts_with("GRPO ") {
            continue;
        }
        updates = updates.saturating_add(
            trace_value(line, "updates=").map_or(0, |value| usize::try_from(value).unwrap_or(0)),
        );
        ops = ops.saturating_add(
            trace_value(line, "ops=").map_or(0, |value| usize::try_from(value).unwrap_or(0)),
        );
        reward_sum = reward_sum.saturating_add(trace_value(line, "mean_reward=").unwrap_or(0));
        groups = groups.saturating_add(1);
    }
    (updates, ops, reward_sum, groups)
}

fn base_iterations(name: &str) -> usize {
    if name.starts_with("prim") {
        3
    } else if name == "rust_lower" {
        2
    } else if name.starts_with("rust") {
        1
    } else {
        3
    }
}

fn build_round_tasks(
    seed: u64,
    round: usize,
    level: usize,
    rust_hard: usize,
) -> Vec<(String, AgentTask)> {
    let round_seed = seed.wrapping_add(
        u64::try_from(round)
            .unwrap_or(0)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15),
    );
    let mut round_tasks: Vec<(String, AgentTask)> = primitive_tasks(round_seed, 6, level)
        .into_iter()
        .enumerate()
        .map(|(index, task)| (format!("prim{index}"), task))
        .collect();
    let tasks: [(&str, TaskBuilder); 6] = [
        ("frame", bplus::frame::task),
        ("swar", bplus::swar::task),
        ("ring", bplus::ring::task),
        ("fsm", bplus::fsm::task),
        ("limits", bplus::limits::task),
        ("modinv", bplus::modinv::task),
    ];
    for (name, build) in tasks {
        let (task, _) = build(seed);
        round_tasks.push((name.to_owned(), task));
    }
    for (name, task) in rust_pool::tasks(round_seed, rust_hard) {
        round_tasks.push((name, task));
    }
    round_tasks
}

fn task_batch(name: &str, rust_batch: usize) -> usize {
    if name.starts_with("rust") {
        rust_batch
    } else {
        bplus::support::BENCH_BATCH
    }
}

#[derive(Default)]
struct RoundStats {
    success: usize,
    nn: usize,
    cegis: usize,
    updates: usize,
    ops: usize,
    reward_sum: i64,
    reward_groups: usize,
    wins: usize,
}

struct Suite {
    rounds: usize,
    seed: u64,
    save_each: bool,
    verbose: bool,
    rust_hard: usize,
    rust_batch: usize,
    replay_steps: usize,
    snowball: std::path::PathBuf,
    root: std::path::PathBuf,
    total_wins: usize,
    total_nn: usize,
    solve_streak: HashMap<String, usize>,
    carried: HashMap<String, (String, bool)>,
    window_rounds: usize,
    window_ms: u128,
    window_wins: usize,
    window_nn: usize,
    started: Instant,
    stats: RoundStats,
}

fn new_suite() -> Option<(Suite, BrainModel, CodeTokenizer)> {
    let rounds = env_usize("BPC_GRPO_ROUNDS", 0);
    if rounds == 0 {
        return None;
    }
    bpc_neuro::enforce_nn_only();
    let Ok(brain) = BrainModel::load_path(&shared_brain_path()) else {
        panic!("cannot load shared brain");
    };
    let tokenizer = CodeTokenizer::seeded();
    let _ = bpc_neuro::gpu_resident::token_logits(&brain, tokenizer.len());
    let _ = bpc_neuro::gpu_resident::attention();
    let suite = Suite {
        rounds,
        seed: env_u64("BPC_GRPO_SEED", 0x9e37_79b9_7f4a_7c15),
        save_each: std::env::var("BPC_GRPO_SAVE_EACH").ok().as_deref() == Some("1"),
        verbose: std::env::var("BPC_GRPO_VERBOSE").ok().as_deref() == Some("1"),
        rust_hard: env_usize("BPC_GRPO_RUST_HARD", 2).min(2),
        rust_batch: env_usize("BPC_GRPO_RUST_BATCH", 16).max(1),
        replay_steps: env_usize("BPC_GRPO_REPLAY_STEPS", 1).clamp(1, 5),
        snowball: replay::snowball_dir(),
        root: std::env::temp_dir().join(format!("bpc-grpo-rounds-{}", std::process::id())),
        total_wins: 0,
        total_nn: 0,
        solve_streak: HashMap::new(),
        carried: HashMap::new(),
        window_rounds: 0,
        window_ms: 0,
        window_wins: 0,
        window_nn: 0,
        started: Instant::now(),
        stats: RoundStats::default(),
    };
    Some((suite, brain, tokenizer))
}

impl Suite {
    fn fast_skip(&self, round: usize, name: &str) -> bool {
        if round.is_multiple_of(10) {
            return false;
        }
        let streak = self.solve_streak.get(name).copied().unwrap_or(0);
        let Some((by, ok)) = self.carried.get(name) else {
            return false;
        };
        if !*ok {
            return false;
        }
        (by == "nn" && streak >= 2) || (by == "cegis" && streak >= 3)
    }

    fn prefill_items(
        &self,
        round: usize,
        round_tasks: &[(String, AgentTask)],
    ) -> Vec<(String, AgentTask)> {
        let mut prefill = Vec::new();
        for (name, task) in round_tasks {
            if self.fast_skip(round, name) {
                continue;
            }
            let batch =
                bpc_neuro::batch_width::FAST_BATCH.min(task_batch(name, self.rust_batch));
            prefill.push((
                name.clone(),
                AgentTask {
                    batch,
                    seed: self.seed,
                    write_target: false,
                    ..task.clone()
                },
            ));
        }
        prefill
    }

    fn try_fast_carry(&mut self, round: usize, name: &str) -> bool {
        if !self.fast_skip(round, name) {
            return false;
        }
        let Some((by, ok)) = self.carried.get(name).cloned() else {
            return false;
        };
        if !(ok && (by == "nn" || by == "cegis")) {
            return false;
        }
        self.stats.success = self.stats.success.saturating_add(1);
        if by == "nn" {
            self.stats.nn = self.stats.nn.saturating_add(1);
        } else {
            self.stats.cegis = self.stats.cegis.saturating_add(1);
        }
        let next = self
            .solve_streak
            .get(name)
            .copied()
            .unwrap_or(0)
            .saturating_add(1);
        self.solve_streak.insert(name.to_owned(), next);
        self.stats.wins = self.stats.wins.saturating_add(1);
        true
    }

    fn process_task(&mut self, brain: &mut BrainModel, round: usize, name: &str, task: AgentTask) {
        if self.try_fast_carry(round, name) {
            return;
        }
        let fast = self.solve_streak.get(name).copied().unwrap_or(0) >= 2;
        let iterations = if fast { 1 } else { base_iterations(name) };
        let batch = bpc_neuro::batch_width::FAST_BATCH.min(task_batch(name, self.rust_batch));
        let agent_task = AgentTask {
            batch,
            iterations,
            write_target: false,
            seed: self.seed,
            ..task
        };
        let task_root = self.root.join(name);
        let _ = fs::create_dir_all(task_root.join(".bpc"));
        let call_start = Instant::now();
        let outcome = run_agent_task_react(&task_root, &agent_task, brain);
        let wall_ms = call_start.elapsed().as_millis();
        match outcome {
            Ok(result) => self.record_task(round, name, &agent_task, &result, iterations, wall_ms),
            Err(error) => eprintln!("GRPO_ROUND round={round} task={name} error={error}"),
        }
    }

    fn record_task(
        &mut self,
        round: usize,
        name: &str,
        agent_task: &AgentTask,
        result: &bpc_neuro::neuro_agent::AgentOutcome,
        iterations: usize,
        wall_ms: u128,
    ) {
        if result.success {
            self.stats.success = self.stats.success.saturating_add(1);
            if result.solved_by == "nn" {
                self.stats.nn = self.stats.nn.saturating_add(1);
            } else if result.solved_by == "cegis" {
                self.stats.cegis = self.stats.cegis.saturating_add(1);
            }
            let prompt = prompt_text(agent_task);
            replay::record_win(
                &self.snowball,
                round,
                name,
                &result.solved_by,
                &prompt,
                &result.prompt_tokens,
                &result.code,
            );
            replay::frontier_mutations(&self.snowball, round, name, &result.code);
            self.stats.wins = self.stats.wins.saturating_add(1);
        }
        let streak = if result.success {
            self.solve_streak
                .get(name)
                .copied()
                .unwrap_or(0)
                .saturating_add(1)
        } else {
            0
        };
        self.solve_streak.insert(name.to_owned(), streak);
        if streak >= 2 {
            self.carried
                .insert(name.to_owned(), (result.solved_by.clone(), result.success));
        }
        if self.verbose {
            eprintln!(
                "GRPO_TASK round={round} task={name} success={} solved_by={} iterations={iterations} elapsed_ms={} wall_ms={wall_ms} gpu_ms={} verify_ms={} vault_ms={}",
                result.success,
                result.solved_by,
                result.elapsed_ms,
                result.gpu_ms,
                result.verify_ms,
                result.vault_ms
            );
            for line in &result.trace {
                if line.starts_with("GRPO ")
                    || line.starts_with("CEGIS")
                    || line.starts_with("EarlyStop")
                    || line.contains("VerifyPool")
                {
                    eprintln!("GRPO_TRACE round={round} task={name} {line}");
                }
            }
        }
        let (updates, ops, rewards, groups) = collect_grpo(&result.trace);
        self.stats.updates = self.stats.updates.saturating_add(updates);
        self.stats.ops = self.stats.ops.saturating_add(ops);
        self.stats.reward_sum = self.stats.reward_sum.saturating_add(rewards);
        self.stats.reward_groups = self.stats.reward_groups.saturating_add(groups);
    }

    fn summarize_window(&mut self, round: usize, level: usize) {
        if self.window_rounds >= 10 {
            let avg_ms = self.window_ms / u128::try_from(self.window_rounds).unwrap_or(1);
            eprintln!(
                "GRPO_SUMMARY rounds={}..{round} avg_round_ms={avg_ms} wins_window={} nn_window={} total_wins={} total_nn={} level={level}",
                round + 1 - self.window_rounds,
                self.window_wins,
                self.window_nn,
                self.total_wins,
                self.total_nn
            );
            self.window_rounds = 0;
            self.window_ms = 0;
            self.window_wins = 0;
            self.window_nn = 0;
        }
    }

    fn run_round(
        &mut self,
        brain: &mut BrainModel,
        tokenizer: &CodeTokenizer,
        round: usize,
    ) -> bool {
        let round_started = Instant::now();
        let progress = self.total_wins.saturating_add(round / 5);
        let level = match progress {
            0 => 0,
            1..=3 => 1,
            4..=11 => 2,
            _ => 3,
        };
        let mut round_tasks = build_round_tasks(self.seed, round, level, self.rust_hard);
        if !round.is_multiple_of(2) {
            round_tasks.retain(|(_, task)| {
                task.language != bpc_neuro::verify_pool::CodeLanguage::Rust
            });
        }
        let task_total = round_tasks.len();
        self.stats = RoundStats::default();
        let tasks_started = Instant::now();
        let wins_before = replay::win_line_count(&self.snowball);
        let prefill = self.prefill_items(round, &round_tasks);
        bpc_neuro::prefill_round(&self.root, brain, tokenizer, &prefill);
        bpc_neuro::grpo::begin_batch();
        for (name, task) in round_tasks {
            self.process_task(brain, round, &name, task);
        }
        let batch_updates = bpc_neuro::grpo::flush_batch(brain, 8);
        let tasks_ms = tasks_started.elapsed().as_millis();
        let replay_started = Instant::now();
        let (replay_pairs, replay_updates) = replay::replay_all(
            &self.snowball,
            brain,
            tokenizer,
            self.replay_steps,
            wins_before,
        );
        let replay_ms = replay_started.elapsed().as_millis();
        let mean_reward = if self.stats.reward_groups == 0 {
            0
        } else {
            self.stats.reward_sum / i64::try_from(self.stats.reward_groups).unwrap_or(1)
        };
        self.total_wins = self.total_wins.saturating_add(self.stats.wins);
        self.total_nn = self.total_nn.saturating_add(self.stats.nn);
        let round_ms = round_started.elapsed().as_millis();
        self.window_rounds = self.window_rounds.saturating_add(1);
        self.window_ms = self.window_ms.saturating_add(round_ms);
        self.window_wins = self.window_wins.saturating_add(self.stats.wins);
        self.window_nn = self.window_nn.saturating_add(self.stats.nn);
        eprintln!(
            "GRPO_ROUND round={round} level={level} tasks={task_total} successes={} nn_solved={} cegis_solved={} wins={} total_wins={} replay_pairs={replay_pairs} replay_updates={replay_updates} updates={} ops={} mean_reward={mean_reward} batch_updates={batch_updates} tasks_ms={tasks_ms} replay_ms={replay_ms} round_ms={round_ms} total_s={}",
            self.stats.success,
            self.stats.nn,
            self.stats.cegis,
            self.stats.wins,
            self.total_wins,
            self.stats.updates,
            self.stats.ops,
            self.started.elapsed().as_secs()
        );
        self.summarize_window(round, level);
        if self.save_each || (round + 1).is_multiple_of(5) || round + 1 == self.rounds {
            let saved = brain.save_path(&shared_brain_path());
            eprintln!("GRPO_CHECKPOINT round={round} saved={}", saved.is_ok());
        }
        self.stats.success >= task_total
    }
}

#[test]
fn grpo_suite_rounds() {
    let Some((mut suite, mut brain, tokenizer)) = new_suite() else {
        return;
    };
    for round in 0..suite.rounds {
        if suite.run_round(&mut brain, &tokenizer, round) {
            break;
        }
    }
    let _ = fs::remove_dir_all(&suite.root);
}
