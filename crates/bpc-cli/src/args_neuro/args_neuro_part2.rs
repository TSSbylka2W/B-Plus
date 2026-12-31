use super::{Command, option_value, parse_usize};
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
