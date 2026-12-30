use super::Command;
pub fn bake_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut input: Option<String> = None;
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
                if input.is_some() {
                    return Err(format!("unexpected argument `{other}`"));
                }
                input = Some(other.to_owned());
            }
        }
    }
    let input = input.ok_or_else(|| "missing weights file path".to_owned())?;
    let output = output.unwrap_or_else(|| "layer_metal.bplus".to_owned());
    Ok(Command::Bake { input, output })
}

pub fn write_command<I>(iter: &mut I, build: fn(String, bool) -> Command) -> Result<Command, String>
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
    Ok(build(path, write))
}

pub fn path_command<I>(iter: &mut I, build: fn(String) -> Command) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let Some(path) = iter.next() else {
        return Err("missing source file path".to_owned());
    };
    reject_extra(iter, build(path))
}

pub fn init_command<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let path = iter.next();
    if let Some(extra) = iter.next() {
        return Err(format!("unexpected argument `{extra}`"));
    }
    if let Some(path) = &path
        && path.starts_with('-')
    {
        return Err(format!("unknown option `{path}`"));
    }
    Ok(Command::Init { path })
}

pub fn reject_extra<I>(iter: &mut I, command: Command) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    if let Some(extra) = iter.next() {
        return Err(format!("unexpected argument `{extra}`"));
    }
    Ok(command)
}
