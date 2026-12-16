#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    Windows,
    Linux,
}

impl Target {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "windows" | "win" => Ok(Self::Windows),
            "linux" => Ok(Self::Linux),
            other => Err(format!(
                "unknown target `{other}` (expected `windows` or `linux`)"
            )),
        }
    }

    pub const fn is_host(self) -> bool {
        (cfg!(windows) && matches!(self, Self::Windows))
            || (cfg!(unix) && matches!(self, Self::Linux))
    }

    pub const fn host() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    Run {
        path: String,
        target: Option<Target>,
        output: Option<String>,
    },
    Check(String),
    Strict(String),
    Doctor,
    Ir(String),
    Hir(String),
    Bir(String),
    Cfg(String),
    Dom(String),
    Loops(String),
    Fmt {
        path: String,
        write: bool,
    },
    Explain {
        code: String,
        json: bool,
    },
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
        "run" => run_command(&mut iter),
        "check" => path_command(&mut iter, Command::Check),
        "strict" => path_command(&mut iter, Command::Strict),
        "ir" => path_command(&mut iter, Command::Ir),
        "hir" => path_command(&mut iter, Command::Hir),
        "bir" | "bpl" => path_command(&mut iter, Command::Bir),
        "cfg" => path_command(&mut iter, Command::Cfg),
        "dom" => path_command(&mut iter, Command::Dom),
        "loops" => path_command(&mut iter, Command::Loops),
        "fmt" => fmt_command(&mut iter),
        "explain" => explain_command(&mut iter),
        "doctor" => reject_extra(&mut iter, Command::Doctor),
        "--version" | "-V" | "version" => reject_extra(&mut iter, Command::Version),
        "--help" | "-h" | "help" => reject_extra(&mut iter, Command::Help),
        other if other.starts_with('-') => Err(format!("unknown option `{other}`")),
        other => run_command(&mut std::iter::once(other.to_owned()).chain(iter)),
    }
}

fn run_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut target: Option<Target> = None;
    let mut output: Option<String> = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--target" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--target`".to_owned())?;
                target = Some(Target::parse(&value)?);
            }
            "-o" | "--output" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--output`".to_owned())?;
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
    Ok(Command::Run {
        path,
        target,
        output,
    })
}

fn fmt_command<I>(iter: &mut I) -> Result<Command, String>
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
    Ok(Command::Fmt { path, write })
}

fn explain_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut code: Option<String> = None;
    let mut json = false;
    while let Some(arg) = iter.next() {
        if let Some(value) = arg.strip_prefix("--format=") {
            json = explain_json(value)?;
        } else if arg == "--format" {
            let value = iter
                .next()
                .ok_or_else(|| "missing value for `--format`".to_owned())?;
            json = explain_json(&value)?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else if code.is_some() {
            return Err(format!("unexpected argument `{arg}`"));
        } else {
            code = Some(arg);
        }
    }
    let code = code.ok_or_else(|| "missing error code (expected E0000)".to_owned())?;
    Ok(Command::Explain { code, json })
}

fn explain_json(value: &str) -> Result<bool, String> {
    crate::explain::parse_format(value).map(|format| format == crate::explain::Format::Json)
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

#[cfg(test)]
mod tests {
    use super::{Command, parse};

    #[test]
    fn parses_ir_and_doctor() {
        assert_eq!(parse(vec!["doctor".to_owned()]), Ok(Command::Doctor));
        assert_eq!(
            parse(vec!["ir".to_owned(), "examples/hello.b+".to_owned()]),
            Ok(Command::Ir("examples/hello.b+".to_owned()))
        );
        assert!(parse(vec!["doctor".to_owned(), "extra".to_owned()]).is_err());
        assert_eq!(
            parse(vec!["strict".to_owned(), "a.b+".to_owned()]),
            Ok(Command::Strict("a.b+".to_owned()))
        );
        assert_eq!(
            parse(vec!["cfg".to_owned(), "a.b+".to_owned()]),
            Ok(Command::Cfg("a.b+".to_owned()))
        );
        assert_eq!(
            parse(vec!["dom".to_owned(), "a.b+".to_owned()]),
            Ok(Command::Dom("a.b+".to_owned()))
        );
        assert_eq!(
            parse(vec!["loops".to_owned(), "a.b+".to_owned()]),
            Ok(Command::Loops("a.b+".to_owned()))
        );
        assert_eq!(
            parse(vec!["hir".to_owned(), "a.b+".to_owned()]),
            Ok(Command::Hir("a.b+".to_owned()))
        );
        assert_eq!(
            parse(vec!["bir".to_owned(), "a.b+".to_owned()]),
            Ok(Command::Bir("a.b+".to_owned()))
        );
        assert_eq!(
            parse(vec!["fmt".to_owned(), "a.b+".to_owned()]),
            Ok(Command::Fmt {
                path: "a.b+".to_owned(),
                write: false
            })
        );
        assert_eq!(
            parse(vec![
                "fmt".to_owned(),
                "--write".to_owned(),
                "a.b+".to_owned()
            ]),
            Ok(Command::Fmt {
                path: "a.b+".to_owned(),
                write: true
            })
        );
        assert!(parse(vec!["fmt".to_owned()]).is_err());
        assert_eq!(
            parse(vec!["bpl".to_owned(), "a.b+".to_owned()]),
            Ok(Command::Bir("a.b+".to_owned()))
        );
        assert_eq!(
            parse(vec!["explain".to_owned(), "E0301".to_owned()]),
            Ok(Command::Explain {
                code: "E0301".to_owned(),
                json: false
            })
        );
        assert_eq!(
            parse(vec![
                "explain".to_owned(),
                "301".to_owned(),
                "--format=json".to_owned()
            ]),
            Ok(Command::Explain {
                code: "301".to_owned(),
                json: true
            })
        );
        assert!(parse(vec!["explain".to_owned()]).is_err());
        assert!(
            parse(vec![
                "explain".to_owned(),
                "E0301".to_owned(),
                "--format=xml".to_owned()
            ])
            .is_err()
        );
    }
}
