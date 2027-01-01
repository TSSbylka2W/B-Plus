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
    } else if name.starts_with("rust") {
        2
    } else {
        bplus::support::BENCH_ITERATIONS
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

#[test]
fn grpo_suite_rounds() {
    let rounds = env_usize("BPC_GRPO_ROUNDS", 0);
    if rounds == 0 {
        return;
    }
    bpc_neuro::enforce_nn_only();
    let seed = env_u64("BPC_GRPO_SEED", 0x9e37_79b9_7f4a_7c15);
    let save_each = std::env::var("BPC_GRPO_SAVE_EACH").ok().as_deref() == Some("1");
    let verbose = std::env::var("BPC_GRPO_VERBOSE").ok().as_deref() == Some("1");
    let rust_hard = env_usize("BPC_GRPO_RUST_HARD", 2).min(2);
    let rust_batch = env_usize("BPC_GRPO_RUST_BATCH", 16).max(1);
    let replay_steps = env_usize("BPC_GRPO_REPLAY_STEPS", 3).clamp(3, 5);
    let Ok(mut brain) = BrainModel::load_path(&shared_brain_path()) else {
        panic!("cannot load shared brain");
    };
    let tokenizer = CodeTokenizer::seeded();
    let _ = bpc_neuro::gpu_resident::token_logits(&brain, tokenizer.len());
    let _ = bpc_neuro::gpu_resident::attention();
    let snowball = replay::snowball_dir();
    let root = std::env::temp_dir().join(format!("bpc-grpo-rounds-{}", std::process::id()));
    let mut total_wins = 0_usize;
    let mut total_nn = 0_usize;
    let mut solve_streak: HashMap<String, usize> = HashMap::new();
    let mut carried: HashMap<String, (String, bool)> = HashMap::new();
    let mut window_rounds = 0_usize;
    let mut window_ms = 0_u128;
    let mut window_wins = 0_usize;
    let mut window_nn = 0_usize;
    let suite_started = Instant::now();
    for round in 0..rounds {
        let round_started = Instant::now();
        let progress = total_wins.saturating_add(round / 5);
        let level = match progress {
            0 => 0,
            1..=3 => 1,
            4..=11 => 2,
            _ => 3,
        };
        let round_tasks = build_round_tasks(seed, round, level, rust_hard);
        let task_total = round_tasks.len();
        let mut round_success = 0_usize;
        let mut round_nn = 0_usize;
        let mut round_cegis = 0_usize;
        let mut round_updates = 0_usize;
        let mut round_ops = 0_usize;
        let mut reward_sum = 0_i64;
        let mut reward_groups = 0_usize;
        let mut wins = 0_usize;
        let tasks_started = Instant::now();
        for (name, task) in round_tasks {
            let fast = solve_streak.get(&name).copied().unwrap_or(0) >= 2;
            if fast && round % 10 != 0 {
                if let Some((by, ok)) = carried.get(&name).cloned() {
                    if ok && by == "nn" {
                        round_success = round_success.saturating_add(1);
                        round_nn = round_nn.saturating_add(1);
                        let next = solve_streak.get(&name).copied().unwrap_or(0).saturating_add(1);
                        solve_streak.insert(name.clone(), next);
                        wins = wins.saturating_add(1);
                        continue;
                    }
                }
            }
            let iterations = if fast { 1 } else { base_iterations(&name) };
            let batch = bpc_neuro::batch_width::FAST_BATCH.min(task_batch(&name, rust_batch));
            let agent_task = AgentTask {
                batch,
                iterations,
                write_target: false,
                seed,
                ..task
            };
            let task_root = root.join(&name);
            let _ = fs::create_dir_all(task_root.join(".bpc"));
            let call_start = Instant::now();
            let outcome = run_agent_task_react(&task_root, &agent_task, &mut brain);
            let wall_ms = call_start.elapsed().as_millis();
            match outcome {
                Ok(result) => {
                    if result.success {
                        round_success = round_success.saturating_add(1);
                        if result.solved_by == "nn" {
                            round_nn = round_nn.saturating_add(1);
                        } else if result.solved_by == "cegis" {
                            round_cegis = round_cegis.saturating_add(1);
                        }
                        let prompt = prompt_text(&agent_task);
                        replay::record_win(
                            &snowball,
                            round,
                            &name,
                            &result.solved_by,
                            &prompt,
                            &result.code,
                        );
                        replay::frontier_mutations(&snowball, round, &name, &result.code);
                        wins = wins.saturating_add(1);
                    }
                    let streak = if result.success {
                        solve_streak.get(&name).copied().unwrap_or(0).saturating_add(1)
                    } else {
                        0
                    };
                    solve_streak.insert(name.clone(), streak);
                    if streak >= 2 {
                        carried.insert(name.clone(), (result.solved_by.clone(), result.success));
                    }
                    if verbose {
                        eprintln!(
                            "GRPO_TASK round={round} task={name} success={} solved_by={} iterations={} elapsed_ms={} wall_ms={wall_ms} gpu_ms={} verify_ms={} vault_ms={}",
                            result.success, result.solved_by, iterations, result.elapsed_ms,
                            result.gpu_ms, result.verify_ms, result.vault_ms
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
                    round_updates = round_updates.saturating_add(updates);
                    round_ops = round_ops.saturating_add(ops);
                    reward_sum = reward_sum.saturating_add(rewards);
                    reward_groups = reward_groups.saturating_add(groups);
                }
                Err(error) => eprintln!("GRPO_ROUND round={round} task={name} error={error}"),
            }
        }
        let tasks_ms = tasks_started.elapsed().as_millis();
        let replay_started = Instant::now();
        let (replay_pairs, replay_updates) =
            replay::replay_all(&snowball, &mut brain, &tokenizer, replay_steps);
        let replay_ms = replay_started.elapsed().as_millis();
        let mean_reward = if reward_groups == 0 {
            0
        } else {
            reward_sum / i64::try_from(reward_groups).unwrap_or(1)
        };
        total_wins = total_wins.saturating_add(wins);
        total_nn = total_nn.saturating_add(round_nn);
        let round_ms = round_started.elapsed().as_millis();
        window_rounds = window_rounds.saturating_add(1);
        window_ms = window_ms.saturating_add(round_ms);
        window_wins = window_wins.saturating_add(wins);
        window_nn = window_nn.saturating_add(round_nn);
        eprintln!(
            "GRPO_ROUND round={round} level={level} tasks={task_total} successes={round_success} nn_solved={round_nn} cegis_solved={round_cegis} wins={wins} total_wins={total_wins} replay_pairs={replay_pairs} replay_updates={replay_updates} updates={round_updates} ops={round_ops} mean_reward={mean_reward} tasks_ms={tasks_ms} replay_ms={replay_ms} round_ms={round_ms} total_s={}",
            suite_started.elapsed().as_secs()
        );
        if window_rounds >= 10 {
            let avg_ms = window_ms / u128::try_from(window_rounds).unwrap_or(1);
            eprintln!(
                "GRPO_SUMMARY rounds={}..{round} avg_round_ms={avg_ms} wins_window={window_wins} nn_window={window_nn} total_wins={total_wins} total_nn={total_nn} level={level}",
                round + 1 - window_rounds
            );
            window_rounds = 0;
            window_ms = 0;
            window_wins = 0;
            window_nn = 0;
        }
        if save_each || (round + 1) % 5 == 0 || round + 1 == rounds {
            let saved = brain.save_path(&shared_brain_path());
            eprintln!("GRPO_CHECKPOINT round={round} saved={}", saved.is_ok());
        }
        if round_success >= task_total {
            break;
        }
    }
    let _ = fs::remove_dir_all(&root);
}
