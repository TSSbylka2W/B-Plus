use crate::args::Command;

pub fn neuro_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let Some(sub) = iter.next() else {
        return Err(
            "missing neuro subcommand (expected `train`, `phase1`, `phase2`, `live`, `corpus`, `agent`, `fix`, `calibrate`, `ask`, or `serve`)"
                .to_owned(),
        );
    };
    match sub.as_str() {
        "train" => neuro_train(iter),
        "sft" => neuro_sft(iter),
        "pretrain" => neuro_pretrain(iter),
        "read" => neuro_read(iter),
        "phase1" => neuro_phase1(iter),
        "phase2" => neuro_phase2(iter),
        "distill" => neuro_distill(iter),
        "live" => neuro_live(iter),
        "opt-twist" => self::args_neuro_part2::neuro_opt_twist(iter),
        "duel-daemon" => self::args_neuro_part2::neuro_duel_daemon(iter),
        "corpus" => neuro_corpus(iter),
        "agent" => neuro_agent(iter),
        "fix" => neuro_fix(iter),
        "calibrate" => neuro_calibrate(iter),
        "migrate" => neuro_migrate(iter),
        "ask" => neuro_ask(iter),
        "serve" => crate::args_neuro_serve::neuro_serve(iter),
        "proxy" => crate::args_neuro_serve::neuro_proxy(iter),
        other => Err(format!(
            "unknown neuro subcommand `{other}` (expected `train`, `phase1`, `phase2`, `live`, `corpus`, `agent`, `fix`, `calibrate`, `ask`, or `serve`)"
        )),
    }
}

fn parse_usize(value: &str, flag: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .map_err(|_| format!("invalid value `{value}` for `{flag}`"))
}

fn neuro_train<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut steps = 500_usize;
    while let Some(arg) = iter.next() {
        if let Some(value) = arg.strip_prefix("--steps=") {
            steps = parse_usize(value, "--steps")?;
        } else if arg == "--steps" {
            let value = iter
                .next()
                .ok_or_else(|| "missing value for `--steps`".to_owned())?;
            steps = parse_usize(&value, "--steps")?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroTrain { steps })
}

fn neuro_sft<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut epochs = 3_usize;
    let mut limit = 280_usize;
    while let Some(arg) = iter.next() {
        if let Some(value) = flag_value(&arg, "--epochs") {
            epochs = parse_usize(&value, "--epochs")?;
        } else if arg == "--epochs" {
            epochs = parse_usize(&next_value(iter, "--epochs")?, "--epochs")?;
        } else if let Some(value) = flag_value(&arg, "--limit") {
            limit = parse_usize(&value, "--limit")?;
        } else if arg == "--limit" {
            limit = parse_usize(&next_value(iter, "--limit")?, "--limit")?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroSft { epochs, limit })
}

fn neuro_distill<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut epochs = 1_usize;
    let mut limit = 24_usize;
    let mut seed = 0x0011_5eed_1234_abcd_u64;
    while let Some(arg) = iter.next() {
        if let Some(value) = flag_value(&arg, "--epochs") {
            epochs = parse_usize(&value, "--epochs")?;
        } else if arg == "--epochs" {
            epochs = parse_usize(&next_value(iter, "--epochs")?, "--epochs")?;
        } else if let Some(value) = flag_value(&arg, "--limit") {
            limit = parse_usize(&value, "--limit")?;
        } else if arg == "--limit" {
            limit = parse_usize(&next_value(iter, "--limit")?, "--limit")?;
        } else if let Some(value) = flag_value(&arg, "--seed") {
            seed = value
                .parse::<u64>()
                .map_err(|_| format!("invalid value `{value}` for `--seed`"))?;
        } else if arg == "--seed" {
            let value = next_value(iter, "--seed")?;
            seed = value
                .parse::<u64>()
                .map_err(|_| format!("invalid value `{value}` for `--seed`"))?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroDistill {
        epochs,
        limit,
        seed,
    })
}

fn next_value<I>(iter: &mut I, flag: &str) -> Result<String, String>
where
    I: Iterator<Item = String>,
{
    iter.next()
        .ok_or_else(|| format!("missing value for `{flag}`"))
}

fn flag_value(arg: &str, name: &str) -> Option<String> {
    arg.strip_prefix(name)
        .and_then(|rest| rest.strip_prefix('='))
        .map(str::to_owned)
}

fn neuro_phase1<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut docs = 65_536_usize;
    let mut samples = 16_384_usize;
    let mut neurons = 4096_usize;
    let mut batch = 128_usize;
    while let Some(arg) = iter.next() {
        if let Some(value) = flag_value(&arg, "--docs") {
            docs = parse_usize(&value, "--docs")?;
        } else if arg == "--docs" {
            docs = parse_usize(&next_value(iter, "--docs")?, "--docs")?;
        } else if let Some(value) = flag_value(&arg, "--samples") {
            samples = parse_usize(&value, "--samples")?;
        } else if arg == "--samples" {
            samples = parse_usize(&next_value(iter, "--samples")?, "--samples")?;
        } else if let Some(value) = flag_value(&arg, "--neurons") {
            neurons = parse_usize(&value, "--neurons")?;
        } else if arg == "--neurons" {
            neurons = parse_usize(&next_value(iter, "--neurons")?, "--neurons")?;
        } else if let Some(value) = flag_value(&arg, "--batch") {
            batch = parse_usize(&value, "--batch")?;
        } else if arg == "--batch" {
            batch = parse_usize(&next_value(iter, "--batch")?, "--batch")?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroPhase1 {
        docs,
        samples,
        neurons,
        batch,
    })
}

fn neuro_agent<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut std_only = false;
    let mut limit = 32_usize;
    let mut apply = false;
    let mut task: Option<String> = None;
    let mut language: Option<String> = None;
    let mut target: Option<String> = None;
    let mut signature: Option<String> = None;
    let mut test: Option<String> = None;
    let mut batch: Option<usize> = None;
    let mut iterations: Option<usize> = None;
    let mut cargo_check = false;
    while let Some(arg) = iter.next() {
        if arg == "--std" {
            std_only = true;
        } else if arg == "--apply" {
            apply = true;
        } else if arg == "--cargo" {
            cargo_check = true;
        } else if let Some(value) = flag_value(&arg, "--task") {
            task = Some(value);
        } else if arg == "--task" {
            task = Some(next_value(iter, "--task")?);
        } else if let Some(value) = flag_value(&arg, "--limit") {
            limit = parse_usize(&value, "--limit")?;
        } else if arg == "--limit" {
            limit = parse_usize(&next_value(iter, "--limit")?, "--limit")?;
        } else if let Some(value) = flag_value(&arg, "--lang") {
            language = Some(value);
        } else if arg == "--lang" {
            language = Some(next_value(iter, "--lang")?);
        } else if let Some(value) = flag_value(&arg, "--target") {
            target = Some(value);
        } else if arg == "--target" {
            target = Some(next_value(iter, "--target")?);
        } else if let Some(value) = flag_value(&arg, "--signature") {
            signature = Some(value);
        } else if arg == "--signature" {
            signature = Some(next_value(iter, "--signature")?);
        } else if let Some(value) = flag_value(&arg, "--test") {
            test = Some(value);
        } else if arg == "--test" {
            test = Some(next_value(iter, "--test")?);
        } else if let Some(value) = flag_value(&arg, "--batch") {
            batch = Some(parse_usize(&value, "--batch")?);
        } else if arg == "--batch" {
            batch = Some(parse_usize(&next_value(iter, "--batch")?, "--batch")?);
        } else if let Some(value) = flag_value(&arg, "--iterations") {
            iterations = Some(parse_usize(&value, "--iterations")?);
        } else if arg == "--iterations" {
            iterations = Some(parse_usize(
                &next_value(iter, "--iterations")?,
                "--iterations",
            )?);
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    if let Some(task) = task {
        if std_only
            || language.is_some()
            || target.is_some()
            || signature.is_some()
            || test.is_some()
        {
            return Err("`--task` cannot be combined with `--std` or inline task flags".to_owned());
        }
        return Ok(Command::NeuroTaskAgent {
            task,
            batch,
            iterations,
            cargo_check,
        });
    }
    if let (Some(language), Some(target), Some(signature)) = (language, target, signature) {
        if std_only {
            return Err("`--std` cannot be combined with task flags".to_owned());
        }
        return Ok(Command::NeuroCodeAgent {
            language,
            target,
            signature,
            test,
            batch: batch.unwrap_or(128),
            iterations: iterations.unwrap_or(8),
            cargo_check,
        });
    }
    if !std_only {
        return Err(
            "`neuro agent` requires `--std`, `--task <file.json>`, or `--lang`, `--target`, `--signature`"
                .to_owned(),
        );
    }
    Ok(Command::NeuroAgent {
        std_only,
        limit,
        apply,
    })
}

fn neuro_fix<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut write = false;
    for arg in iter {
        match arg.as_str() {
            "-w" | "--write" => write = true,
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other => {
                if path.is_some() {
                    return Err(format!("unexpected argument `{other}`"));
                }
                path = Some(other.to_owned());
            }
        }
    }
    let path = path.ok_or_else(|| "missing source file path".to_owned())?;
    Ok(Command::NeuroFix { path, write })
}

fn option_value<I>(arg: &str, flag: &str, iter: &mut I) -> Result<Option<String>, String>
where
    I: Iterator<Item = String>,
{
    if arg == flag {
        return iter
            .next()
            .map(Some)
            .ok_or_else(|| format!("missing value for `{flag}`"));
    }
    Ok(arg
        .strip_prefix(flag)
        .and_then(|rest| rest.strip_prefix('='))
        .map(str::to_owned))
}

fn neuro_calibrate<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut root: Option<String> = None;
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--root", iter)? {
            root = Some(value);
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroCalibrate { root })
}

fn neuro_migrate<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut root: Option<String> = None;
    let mut iterations = 8_usize;
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--root", iter)? {
            root = Some(value);
        } else if let Some(value) = option_value(&arg, "--iterations", iter)? {
            iterations = value
                .parse::<usize>()
                .map_err(|_| format!("invalid value `{value}` for `--iterations`"))?
                .clamp(1, 8);
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    let root = root.ok_or_else(|| "`neuro migrate` requires `--root <dir>`".to_owned())?;
    Ok(Command::NeuroMigrate { root, iterations })
}

mod args_neuro_part1;
#[cfg(test)]
mod tests;
pub use self::args_neuro_part1::*;
mod args_neuro_part2;
pub use self::args_neuro_part2::*;
