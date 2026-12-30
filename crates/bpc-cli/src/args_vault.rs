use crate::args::Command;
use bpc_vault::{CORE_LAYERS, DEFAULT_BUDGET};

pub fn vault_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let Some(sub) = iter.next() else {
        return Err("missing vault subcommand (expected `query`, `index`, or `sync`)".to_owned());
    };
    match sub.as_str() {
        "query" => vault_query(iter),
        "index" => vault_index(iter),
        "sync" | "sync-tree" => vault_sync(iter),
        other => Err(format!(
            "unknown vault subcommand `{other}` (expected `query`, `index`, or `sync`)"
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
    let mut layers = CORE_LAYERS;
    let mut budget = DEFAULT_BUDGET;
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

fn vault_root<I>(iter: &mut I) -> Result<Option<String>, String>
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
    Ok(root)
}

fn vault_index<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    Ok(Command::VaultIndex {
        root: vault_root(iter)?,
    })
}

fn vault_sync<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    Ok(Command::VaultSync {
        root: vault_root(iter)?,
    })
}
