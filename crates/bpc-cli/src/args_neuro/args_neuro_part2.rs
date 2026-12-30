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
