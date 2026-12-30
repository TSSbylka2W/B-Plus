use crate::args::Command;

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

fn parse_usize(value: &str, flag: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .map_err(|_| format!("invalid value `{value}` for `{flag}`"))
}

fn parse_port(value: &str) -> Result<u16, String> {
    value
        .parse::<u16>()
        .map_err(|_| format!("invalid value `{value}` for `--port`"))
}

fn parse_u64(value: &str, flag: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("invalid value `{value}` for `{flag}`"))
}

pub fn neuro_serve<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut host = "127.0.0.1".to_owned();
    let mut port = 8787_u16;
    let mut brain: Option<String> = None;
    let mut root: Option<String> = None;
    let mut max_new = 64_usize;
    let mut idle_timeout = 3600_u64;
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--host", iter)? {
            host = value;
        } else if let Some(value) = option_value(&arg, "--port", iter)? {
            port = parse_port(&value)?;
        } else if let Some(value) = option_value(&arg, "--brain", iter)? {
            brain = Some(value);
        } else if let Some(value) = option_value(&arg, "--root", iter)? {
            root = Some(value);
        } else if let Some(value) = option_value(&arg, "--max-new", iter)? {
            max_new = parse_usize(&value, "--max-new")?;
        } else if let Some(value) = option_value(&arg, "--idle-timeout", iter)? {
            idle_timeout = parse_u64(&value, "--idle-timeout")?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroServe {
        host,
        port,
        brain,
        root,
        max_new,
        idle_timeout,
    })
}

pub fn neuro_proxy<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut listen_host = "127.0.0.1".to_owned();
    let mut listen_port = 8788_u16;
    let mut host = "127.0.0.1".to_owned();
    let mut port = 8787_u16;
    let mut brain: Option<String> = None;
    let mut root: Option<String> = None;
    let mut idle_timeout = 3600_u64;
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--listen-host", iter)? {
            listen_host = value;
        } else if let Some(value) = option_value(&arg, "--listen-port", iter)? {
            listen_port = parse_port(&value)?;
        } else if let Some(value) = option_value(&arg, "--host", iter)? {
            host = value;
        } else if let Some(value) = option_value(&arg, "--port", iter)? {
            port = parse_port(&value)?;
        } else if let Some(value) = option_value(&arg, "--brain", iter)? {
            brain = Some(value);
        } else if let Some(value) = option_value(&arg, "--root", iter)? {
            root = Some(value);
        } else if let Some(value) = option_value(&arg, "--idle-timeout", iter)? {
            idle_timeout = parse_u64(&value, "--idle-timeout")?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::NeuroProxy {
        listen_host,
        listen_port,
        host,
        port,
        brain,
        root,
        idle_timeout,
    })
}
