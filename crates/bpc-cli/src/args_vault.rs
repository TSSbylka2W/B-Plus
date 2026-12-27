use crate::args::Command;

pub fn vault_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let Some(sub) = iter.next() else {
        return Err("missing vault subcommand (expected `query` or `index`)".to_owned());
    };
    match sub.as_str() {
        "query" => vault_query(iter),
        "index" => vault_index(iter),
        other => Err(format!(
            "unknown vault subcommand `{other}` (expected `query` or `index`)"
        )),
    }
}

fn parse_usize(value: &str, flag: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .map_err(|_| format!("invalid value `{value}` for `{flag}`"))
}

fn parse_layers(value: &str, flag: &str) -> Result<u8, String> {
    value
        .parse::<u8>()
        .map_err(|_| format!("invalid value `{value}` for `{flag}`"))
}

fn vault_query<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut query: Option<String> = None;
    let mut layers = 127_u8;
    let mut budget = 4000_usize;
    while let Some(arg) = iter.next() {
        if let Some(value) = arg.strip_prefix("--layers=") {
            layers = parse_layers(value, "--layers")?;
        } else if arg == "--layers" {
            let value = iter
                .next()
                .ok_or_else(|| "missing value for `--layers`".to_owned())?;
            layers = parse_layers(&value, "--layers")?;
        } else if let Some(value) = arg.strip_prefix("--budget=") {
            budget = parse_usize(value, "--budget")?;
        } else if arg == "--budget" {
            let value = iter
                .next()
                .ok_or_else(|| "missing value for `--budget`".to_owned())?;
            budget = parse_usize(&value, "--budget")?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else if query.is_some() {
            return Err(format!("unexpected argument `{arg}`"));
        } else {
            query = Some(arg);
        }
    }
    if layers > 127 {
        return Err("`--layers` must be a 7-bit mask between 0 and 127".to_owned());
    }
    let query = query.unwrap_or_default();
    Ok(Command::VaultQuery {
        query,
        layers,
        budget,
    })
}

fn vault_index<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut root: Option<String> = None;
    while let Some(arg) = iter.next() {
        if arg == "--root" {
            let value = iter
                .next()
                .ok_or_else(|| "missing value for `--root`".to_owned())?;
            root = Some(value);
        } else if let Some(value) = arg.strip_prefix("--root=") {
            root = Some(value.to_owned());
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else if root.is_none() {
            root = Some(arg);
        } else {
            return Err(format!("unexpected argument `{arg}`"));
        }
    }
    Ok(Command::VaultIndex { root })
}
