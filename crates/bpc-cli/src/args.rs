#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    Run(String),
    Check(String),
    Help,
    Version,
}

pub fn parse<I>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let Some(first) = iter.next() else {
        return Ok(Command::Help);
    };
    match first.as_str() {
        "run" => path_command(&mut iter, Command::Run),
        "check" => path_command(&mut iter, Command::Check),
        "--version" | "-V" | "version" => reject_extra(&mut iter, Command::Version),
        "--help" | "-h" | "help" => reject_extra(&mut iter, Command::Help),
        other if other.starts_with('-') => Err(format!("unknown option `{other}`")),
        other => reject_extra(&mut iter, Command::Run(other.to_owned())),
    }
}

fn path_command<I>(iter: &mut I, build: fn(String) -> Command) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let Some(path) = iter.next() else {
        return Err("missing source file path".to_owned());
    };
    reject_extra(iter, build(path))
}

fn reject_extra<I>(iter: &mut I, command: Command) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    if let Some(extra) = iter.next() {
        return Err(format!("unexpected argument `{extra}`"));
    }
    Ok(command)
}
