use crate::args::Command;

pub fn synth_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let Some(subcommand) = iter.next() else {
        return Err("missing synth subcommand (expected `axioms` or `deduce`)".to_owned());
    };
    match subcommand.as_str() {
        "axioms" => synth_axioms(iter),
        "deduce" => synth_deduce(iter),
        other => Err(format!(
            "unknown synth subcommand `{other}` (expected `axioms` or `deduce`)"
        )),
    }
}

fn synth_axioms<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut output: Option<String> = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-o" | "--output" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `-o`".to_owned())?;
                output = Some(value);
            }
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
    Ok(Command::SynthAxioms { path, output })
}

fn synth_deduce<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut goal: Option<String> = None;
    let mut params: Vec<String> = Vec::new();
    let mut requires: Vec<String> = Vec::new();
    let mut substitute: Option<String> = None;
    let mut output: Option<String> = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--goal" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--goal`".to_owned())?;
                goal = Some(value);
            }
            "--param" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--param`".to_owned())?;
                params.push(value);
            }
            "--require" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--require`".to_owned())?;
                requires.push(value);
            }
            "--substitute" | "--site" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--substitute`".to_owned())?;
                substitute = Some(value);
            }
            "-o" | "--output" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `-o`".to_owned())?;
                output = Some(value);
            }
            other if other.starts_with("--goal=") => {
                goal = Some(other["--goal=".len()..].to_owned());
            }
            other if other.starts_with("--param=") => {
                params.push(other["--param=".len()..].to_owned());
            }
            other if other.starts_with("--require=") => {
                requires.push(other["--require=".len()..].to_owned());
            }
            other if other.starts_with("--substitute=") => {
                substitute = Some(other["--substitute=".len()..].to_owned());
            }
            other if other.starts_with("--site=") => {
                substitute = Some(other["--site=".len()..].to_owned());
            }
            other if other.starts_with("--output=") => {
                output = Some(other["--output=".len()..].to_owned());
            }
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
    let goal = goal.ok_or_else(|| "missing `--goal <expr>`".to_owned())?;
    Ok(Command::SynthDeduce {
        path,
        goal,
        params,
        requires,
        substitute,
        output,
    })
}
