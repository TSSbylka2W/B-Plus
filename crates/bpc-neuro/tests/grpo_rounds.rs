#![allow(dead_code)]

mod bench_brain;
mod bplus;

use bpc_neuro::bplus_primitives::primitive_tasks;
use bpc_neuro::brain_distill::{DistillConfig, encode_example, train_teacher_forced};
use bpc_neuro::brain_model::{BrainModel, shared_brain_path};
use bpc_neuro::code_tokenizer::CodeTokenizer;
use bpc_neuro::neuro_agent::{AgentTask, run_agent_task_on_brain};
use std::fs;
use std::io::Write;
use std::path::Path;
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
        reward_sum =
            reward_sum.saturating_add(trace_value(line, "mean_reward=").unwrap_or(0));
        groups = groups.saturating_add(1);
    }
    (updates, ops, reward_sum, groups)
}

fn snowball_dir() -> std::path::PathBuf {
    std::env::var("BPC_SNOWBALL_DIR").map_or_else(
        |_| std::path::PathBuf::from("R:/bpc-snowball"),
        std::path::PathBuf::from,
    )
}

fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn append_jsonl(path: &Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

fn record_win(dir: &Path, round: usize, task: &str, source: &str) {
    let line = format!(
        "{{\"round\":{round},\"task\":\"{}\",\"source\":\"{}\"}}",
        json_escape(task),
        json_escape(source)
    );
    append_jsonl(&dir.join("replay_wins.jsonl"), &line);
}

fn replay_win(brain: &mut BrainModel, tokenizer: &CodeTokenizer, signature: &str, source: &str) -> usize {
    let prompt = format!("{signature} ");
    let Some(example) = encode_example(tokenizer, &prompt, source) else {
        return 0;
    };
    let examples = vec![example; 5];
    let config = DistillConfig {
        epochs: 1,
        ..DistillConfig::default()
    };
    let report = train_teacher_forced(brain, tokenizer, &examples, &config);
    report.updates
}

fn frontier_mutations(dir: &Path, round: usize, task: &str, source: &str) {
    let trimmed = source.trim_end();
    let body = trimmed.strip_suffix('}').unwrap_or(trimmed);
    for index in 0..8_usize {
        let mutated = format!(
            "{body}let frontier_{index}: i64 = {index} + {index}\n}}\n"
        );
        let line = format!(
            "{{\"round\":{round},\"parent\":\"{}\",\"mutation\":{index},\"source\":\"{}\"}}",
            json_escape(task),
            json_escape(&mutated)
        );
        append_jsonl(&dir.join("frontier.jsonl"), &line);
    }
}

#[test]
fn grpo_suite_rounds() {
    let rounds = env_usize("BPC_GRPO_ROUNDS", 0);
    if rounds == 0 {
        return;
    }
    let seed = env_u64("BPC_GRPO_SEED", 0x9e37_79b9_7f4a_7c15);
    let save_each = std::env::var("BPC_GRPO_SAVE_EACH").ok().as_deref() == Some("1");
    let Ok(mut brain) = BrainModel::load_path(&shared_brain_path()) else {
        panic!("cannot load shared brain");
    };
    let tokenizer = CodeTokenizer::seeded();
    let snowball = snowball_dir();
    let tasks: [(&str, TaskBuilder); 6] = [
        ("frame", bplus::frame::task),
        ("swar", bplus::swar::task),
        ("ring", bplus::ring::task),
        ("fsm", bplus::fsm::task),
        ("limits", bplus::limits::task),
        ("modinv", bplus::modinv::task),
    ];
    let root = std::env::temp_dir().join(format!("bpc-grpo-rounds-{}", std::process::id()));
    let mut best_nn = 0_usize;
    let mut best_success = 0_usize;
    let mut total_wins = 0_usize;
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
        let mut round_tasks: Vec<(String, AgentTask)> = primitive_tasks(
            seed.wrapping_add(
                u64::try_from(round)
                    .unwrap_or(0)
                    .wrapping_mul(0x9e37_79b9_7f4a_7c15),
            ),
            6,
            level,
        )
        .into_iter()
        .enumerate()
        .map(|(index, task)| (format!("prim{index}"), task))
        .collect();
        for (name, build) in tasks {
            let (task, _) = build(seed);
            round_tasks.push((name.to_owned(), task));
        }
        let task_total = round_tasks.len();
        let mut round_success = 0_usize;
        let mut round_nn = 0_usize;
        let mut round_updates = 0_usize;
        let mut round_ops = 0_usize;
        let mut reward_sum = 0_i64;
        let mut reward_groups = 0_usize;
        let mut replay_updates = 0_usize;
        let mut wins = 0_usize;
        for (name, task) in round_tasks {
            let iterations = if name.starts_with("prim") {
                3
            } else {
                bplus::support::BENCH_ITERATIONS
            };
            let agent_task = AgentTask {
                batch: bplus::support::BENCH_BATCH,
                iterations,
                write_target: false,
                seed,
                ..task
            };
            let task_root = root.join(format!("r{round}-{name}"));
            let _ = fs::create_dir_all(task_root.join(".bpc"));
            let outcome = run_agent_task_on_brain(&task_root, &agent_task, &mut brain);
            let _ = fs::remove_dir_all(&task_root);
            match outcome {
                Ok(result) => {
                    if result.success {
                        round_success = round_success.saturating_add(1);
                        if result.solved_by == "nn" || result.solved_by == "cegis" {
                            round_nn = round_nn.saturating_add(1);
                        }
                        if result.solved_by == "nn" {
                            record_win(&snowball, round, &name, &result.code);
                            replay_updates = replay_updates.saturating_add(replay_win(
                                &mut brain,
                                &tokenizer,
                                &agent_task.signature,
                                &result.code,
                            ));
                            frontier_mutations(&snowball, round, &name, &result.code);
                            wins = wins.saturating_add(1);
                        }
                    }
                    eprintln!(
                        "GRPO_TASK round={round} task={name} success={} solved_by={} elapsed_ms={}",
                        result.success, result.solved_by, result.elapsed_ms
                    );
                    if std::env::var("BPC_GRPO_DUMP").ok().as_deref() == Some("1") {
                        eprintln!(
                            "GRPO_CODE round={round} task={name} reward={} diag={} code={}",
                            result.best_reward_milli,
                            result.diagnostics.replace('\n', " | "),
                            result.code.replace('\n', "\\n")
                        );
                    }
                    for line in &result.trace {
                        if line.contains("gpu-resident")
                            || line.starts_with("GRPO ")
                            || line.contains("VerifyPool")
                            || line.contains("CEGIS")
                        {
                            eprintln!("GRPO_TRACE round={round} task={name} {line}");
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
        let mean_reward = if reward_groups == 0 {
            0
        } else {
            reward_sum / i64::try_from(reward_groups).unwrap_or(1)
        };
        eprintln!(
            "GRPO_RESIDENT round={round} {}",
            bpc_neuro::gpu_resident::resident_report()
        );
        let improved = round_nn > best_nn || round_success > best_success;
        if improved {
            best_nn = round_nn.max(best_nn);
            best_success = round_success.max(best_success);
        }
        if improved || save_each {
            let saved = brain.save_path(&shared_brain_path());
            eprintln!("GRPO_CHECKPOINT round={round} saved={}", saved.is_ok());
        }
        total_wins = total_wins.saturating_add(wins);
        eprintln!(
            "GRPO_ROUND round={round} level={level} successes={round_success} nn_solved={round_nn} wins={wins} total_wins={total_wins} replay_updates={replay_updates} updates={round_updates} ops={round_ops} mean_reward={mean_reward} round_ms={} total_s={}",
            round_started.elapsed().as_millis(),
            suite_started.elapsed().as_secs()
        );
        if round_success >= task_total {
            break;
        }
    }
}
