use crate::args::Command;

pub fn explain_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut code: Option<String> = None;
    let mut format = crate::explain::Format::Human;
    while let Some(arg) = iter.next() {
        if let Some(value) = arg.strip_prefix("--format=") {
            format = crate::explain::parse_format(value)?;
        } else if arg == "--format" {
            let value = iter
                .next()
                .ok_or_else(|| "missing value for `--format`".to_owned())?;
            format = crate::explain::parse_format(&value)?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else if code.is_some() {
            return Err(format!("unexpected argument `{arg}`"));
        } else {
            code = Some(arg);
        }
    }
    let code = code.ok_or_else(|| "missing error code (expected E0000)".to_owned())?;
    Ok(Command::Explain {
        code,
        json: format != crate::explain::Format::Human,
        agent: format == crate::explain::Format::Agent,
    })
}

pub fn graph_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut html = false;
    let mut output: Option<String> = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--mermaid" => html = false,
            "--html" => html = true,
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
    Ok(Command::Graph { path, html, output })
}

pub fn dll_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut output: Option<String> = None;
    let mut exports: Vec<String> = Vec::new();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-o" | "--output" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `-o`".to_owned())?;
                output = Some(value);
            }
            "-exports" | "--exports" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `-exports`".to_owned())?;
                push_exports(&mut exports, &value);
            }
            other => {
                if let Some(value) = other
                    .strip_prefix("--exports=")
                    .or_else(|| other.strip_prefix("-exports="))
                {
                    push_exports(&mut exports, value);
                } else if other.starts_with('-') {
                    return Err(format!("unknown option `{other}`"));
                } else if path.is_some() {
                    return Err(format!("unexpected argument `{other}`"));
                } else {
                    path = Some(other.to_owned());
                }
            }
        }
    }
    let path = path.ok_or_else(|| "missing source file path".to_owned())?;
    exports.sort();
    exports.dedup();
    Ok(Command::Dll {
        path,
        output,
        exports,
    })
}

pub fn hlsl_command<I>(iter: &mut I) -> Result<Command, String>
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
    Ok(Command::Hlsl { path, output })
}

pub fn emit_llvm_command<I>(iter: &mut I) -> Result<Command, String>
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
    Ok(Command::EmitLlvm { path, output })
}

fn push_exports(exports: &mut Vec<String>, value: &str) {
    for name in value.split(',') {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            exports.push(trimmed.to_owned());
        }
    }
}
