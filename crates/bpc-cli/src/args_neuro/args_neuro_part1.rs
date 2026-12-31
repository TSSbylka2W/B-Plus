use super::{Command, option_value, parse_usize};
pub fn neuro_ask<I>(iter: &mut I) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut brain: Option<String> = None;
    let mut root: Option<String> = None;
    let mut max_new = 128_usize;
    let mut parts: Vec<String> = Vec::new();
    while let Some(arg) = iter.next() {
        if let Some(value) = option_value(&arg, "--brain", iter)? {
            brain = Some(value);
        } else if let Some(value) = option_value(&arg, "--root", iter)? {
            root = Some(value);
        } else if let Some(value) = option_value(&arg, "--max-new", iter)? {
            max_new = parse_usize(&value, "--max-new")?;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option `{arg}`"));
        } else {
            parts.push(arg);
        }
    }
    if parts.is_empty() {
        return Err("missing ask query".to_owned());
    }
    Ok(Command::NeuroAsk {
        query: parts.join(" "),
        brain,
        root,
        max_new,
    })
}
