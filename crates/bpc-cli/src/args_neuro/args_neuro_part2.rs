use super::{Command, option_value, parse_usize};
pub fn neuro_opt_twist<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut cycles = 1_usize;
    let mut target = "cpu".to_owned();
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--cycles", iter)? {
            cycles = parse_usize(&value, "--cycles")?;
        } else if let Some(value) = option_value(&arg, "--target", iter)? {
            target = parse_target(&value)?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroOptTwist { cycles, target })
}

pub fn neuro_duel_daemon<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut iterations = 0_usize;
    let mut target = "cpu".to_owned();
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--iterations", iter)? {
            iterations = parse_usize(&value, "--iterations")?;
        } else if let Some(value) = option_value(&arg, "--target", iter)? {
            target = parse_target(&value)?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroDuelDaemon { iterations, target })
}

fn parse_target(value: &str) -> Result<String, String> {
    match value {
        "cpu" | "gpu" | "hybrid" => Ok(value.to_owned()),
        _ => Err(format!(
            "invalid target `{value}` (expected cpu, gpu, or hybrid)"
        )),
    }
}

pub fn neuro_corpus<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut count = bpc_neuro::corpus_gen::DEFAULT_GENERATED_BPLUS;
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--count", iter)? {
            count = parse_usize(&value, "--count")?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroCorpus { count })
}

pub fn neuro_phase2<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let defaults = bpc_neuro::phase2::Phase2Config::default();
    let mut tasks = defaults.max_tasks;
    let mut batch = defaults.batch;
    let mut iterations = defaults.iterations;
    let mut clippy = defaults.clippy;
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--tasks", iter)? {
            tasks = parse_usize(&value, "--tasks")?;
        } else if let Some(value) = option_value(&arg, "--batch", iter)? {
            batch = parse_usize(&value, "--batch")?;
        } else if let Some(value) = option_value(&arg, "--iterations", iter)? {
            iterations = parse_usize(&value, "--iterations")?;
        } else if arg == "--no-clippy" {
            clippy = false;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroPhase2 {
        tasks,
        batch,
        iterations,
        clippy,
    })
}

pub fn neuro_live<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut cycles = 0_usize;
    let mut interval_ms = 1000_usize;
    let mut pause_poll_ms = 250_usize;
    let mut auto_train = false;
    let mut auto_rounds = 1_usize;
    let mut auto_tasks = 128_usize;
    let mut auto_batch = 256_usize;
    let mut auto_iterations = 4_usize;
    let mut auto_samples = 1_usize;
    let mut auto_seed = 0x0011_5eed_1234_abcd_u64;
    let mut say = None;
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--cycles", iter)? {
            cycles = parse_usize(&value, "--cycles")?;
        } else if let Some(value) = option_value(&arg, "--interval-ms", iter)? {
            interval_ms = parse_usize(&value, "--interval-ms")?;
        } else if let Some(value) = option_value(&arg, "--pause-ms", iter)? {
            pause_poll_ms = parse_usize(&value, "--pause-ms")?;
        } else if arg == "--auto-train" {
            auto_train = true;
        } else if let Some(value) = option_value(&arg, "--auto-rounds", iter)? {
            auto_rounds = parse_usize(&value, "--auto-rounds")?;
        } else if let Some(value) = option_value(&arg, "--auto-tasks", iter)? {
            auto_tasks = parse_usize(&value, "--auto-tasks")?;
        } else if let Some(value) = option_value(&arg, "--auto-batch", iter)? {
            auto_batch = parse_usize(&value, "--auto-batch")?;
        } else if let Some(value) = option_value(&arg, "--auto-iterations", iter)? {
            auto_iterations = parse_usize(&value, "--auto-iterations")?;
        } else if let Some(value) = option_value(&arg, "--auto-samples", iter)? {
            auto_samples = parse_usize(&value, "--auto-samples")?;
        } else if let Some(value) = option_value(&arg, "--auto-seed", iter)? {
            auto_seed = value
                .parse::<u64>()
                .map_err(|_| format!("invalid value `{value}` for `--auto-seed`"))?;
        } else if let Some(value) = option_value(&arg, "--say", iter)? {
            say = Some(value);
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroLive {
        cycles,
        interval_ms,
        pause_poll_ms,
        auto_train,
        auto_rounds,
        auto_tasks,
        auto_batch,
        auto_iterations,
        auto_samples,
        auto_seed,
        say,
    })
}

pub fn neuro_pretrain<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut corpus: Option<String> = None;
    let mut max_bytes = 4_000_000_usize;
    let mut steps = 500_usize;
    let mut vocab = 2048_usize;
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--corpus", iter)? {
            corpus = Some(value);
        } else if let Some(value) = option_value(&arg, "--max-bytes", iter)? {
            max_bytes = parse_usize(&value, "--max-bytes")?;
        } else if let Some(value) = option_value(&arg, "--steps", iter)? {
            steps = parse_usize(&value, "--steps")?;
        } else if let Some(value) = option_value(&arg, "--vocab", iter)? {
            vocab = parse_usize(&value, "--vocab")?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else if corpus.is_none() {
            corpus = Some(arg);
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    let corpus = corpus.ok_or_else(|| "`neuro pretrain` requires `--corpus <path>`".to_owned())?;
    Ok(Command::NeuroPretrain {
        corpus,
        max_bytes,
        steps,
        vocab,
    })
}

pub fn neuro_read<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut limit = 64_usize;
    let mut replay = true;
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--path", iter)? {
            path = Some(value);
        } else if let Some(value) = option_value(&arg, "--limit", iter)? {
            limit = parse_usize(&value, "--limit")?;
        } else if arg == "--no-replay" {
            replay = false;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else if path.is_none() {
            path = Some(arg);
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    let path = path.ok_or_else(|| "`neuro read` requires a path".to_owned())?;
    Ok(Command::NeuroRead {
        path,
        limit,
        replay,
    })
}
