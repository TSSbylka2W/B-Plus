use crate::verify_pool_types::CodeLanguage;

fn extension(language: CodeLanguage) -> &'static str {
    match language {
        CodeLanguage::Rust => "rs",
        CodeLanguage::BPlus => "bplus",
    }
}

pub fn module_path(name: &str, crate_name: &str, language: CodeLanguage) -> String {
    if crate_name.is_empty() {
        format!("src/{name}.{}", extension(language))
    } else {
        format!("crates/{crate_name}/src/{name}.{}", extension(language))
    }
}

pub fn sanitize_name(text: &str) -> String {
    let mut out = String::new();
    let mut last_us = true;
    for ch in text.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_us = false;
        } else if !last_us && !out.is_empty() {
            out.push('_');
            last_us = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "solution".to_owned()
    } else {
        out
    }
}

pub fn parse_crate_prefix(text: &str) -> (Option<String>, &str) {
    let lower = text.to_ascii_lowercase();
    if !lower.starts_with("crate ") {
        return (None, text);
    }
    let rest = text.get(6..).unwrap_or("").trim_start();
    let end = rest
        .char_indices()
        .find(|(_, ch)| !(ch.is_ascii_alphanumeric() || *ch == '_'))
        .map_or(rest.len(), |(index, _)| index);
    let raw = rest.get(..end).unwrap_or("");
    if raw.is_empty()
        || !raw
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
    {
        return (None, text);
    }
    let tail = rest.get(end..).unwrap_or("").trim_start();
    let tail = tail
        .strip_prefix(':')
        .map_or(tail, |value| value.trim_start());
    (Some(sanitize_name(raw)), tail.trim())
}
