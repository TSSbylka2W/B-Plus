use crate::neuro_json::{Json, escape, parse};

pub(super) struct ToolSpec {
    pub(super) name: String,
    pub(super) props: Vec<(String, String)>,
}

pub(super) struct ToolCall {
    pub(super) name: String,
    pub(super) arguments: String,
}

fn parse_props(schema: &Json) -> Vec<(String, String)> {
    let Some(Json::Obj(pairs)) = schema.get("properties") else {
        return Vec::new();
    };
    pairs
        .iter()
        .map(|(name, value)| {
            let ty = value
                .get("type")
                .and_then(Json::as_str)
                .unwrap_or("string")
                .to_owned();
            (name.clone(), ty)
        })
        .collect()
}

fn parse_tools(root: &Json) -> Vec<ToolSpec> {
    let Some(items) = root.get("tools").and_then(Json::as_array) else {
        return Vec::new();
    };
    let mut specs = Vec::new();
    for item in items {
        let function = item.get("function").unwrap_or(item);
        let Some(name) = function.get("name").and_then(Json::as_str) else {
            continue;
        };
        let props = function.get("parameters").map_or_default(parse_props);
        specs.push(ToolSpec {
            name: name.to_owned(),
            props,
        });
    }
    specs
}

fn tokens(text: &str) -> Vec<String> {
    text.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn select_tool<'a>(specs: &'a [ToolSpec], prompt: &str) -> Option<&'a ToolSpec> {
    let words = tokens(prompt);
    for spec in specs {
        let name = spec.name.to_lowercase();
        if words.contains(&name) {
            return Some(spec);
        }
    }
    if specs.len() != 1 {
        return None;
    }
    let lower = prompt.to_lowercase();
    let action = words.iter().any(|word| {
        matches!(
            word.as_str(),
            "call" | "tool" | "use" | "invoke" | "run" | "вызови" | "используй" | "запусти"
        )
    }) || lower.contains("call ")
        || lower.contains("use ")
        || lower.contains("вызов");
    action.then(|| specs.first()).flatten()
}

fn find_call_json(prompt: &str, name: &str) -> Option<String> {
    let lower = prompt.to_lowercase();
    let needle = name.to_lowercase();
    let mut cursor = 0_usize;
    while cursor < lower.len() {
        let offset = lower.get(cursor..)?.find(&needle)?;
        let after = cursor.saturating_add(offset).saturating_add(needle.len());
        let rest = prompt.get(after..)?;
        let trimmed = rest.trim_start();
        if let Some(inner) = trimmed.strip_prefix('(')
            && let Some(close) = inner.find(')')
        {
            let arg = inner.get(..close).unwrap_or("").trim();
            if arg.starts_with('{') && parse(arg).is_some() {
                return Some(arg.to_owned());
            }
        }
        cursor = after;
    }
    None
}

fn find_key_end(text: &str, key: &str) -> Option<usize> {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    let needle = key.to_lowercase();
    let mut cursor = 0_usize;
    while cursor < bytes.len() {
        let offset = lower.get(cursor..)?.find(&needle)?;
        let start = cursor.saturating_add(offset);
        let end = start.saturating_add(needle.len());
        let before =
            start == 0 || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
        let after =
            end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
        if before && after {
            return Some(end);
        }
        cursor = end;
    }
    None
}

fn quoted_value(text: &str, quote: char) -> Option<String> {
    let rest = text.strip_prefix(quote)?;
    let end = rest.find(quote)?;
    Some(rest.get(..end)?.to_owned())
}

fn extract_field(prompt: &str, key: &str) -> Option<String> {
    let end = find_key_end(prompt, key)?;
    let rest = prompt.get(end..)?;
    let trimmed = rest.trim_start();
    let after_sep = trimmed
        .strip_prefix(':')
        .or_else(|| trimmed.strip_prefix('='))
        .map_or(trimmed, str::trim_start);
    if after_sep.starts_with('"') {
        return quoted_value(after_sep, '"');
    }
    if after_sep.starts_with('\'') {
        return quoted_value(after_sep, '\'');
    }
    let raw: String = after_sep
        .chars()
        .take_while(|ch| !ch.is_whitespace() && !matches!(ch, ',' | ')' | '}' | ']' | ';'))
        .collect();
    let cleaned = raw.trim_matches(|ch: char| matches!(ch, '.' | ':' | '"' | '\''));
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_owned())
    }
}

fn typed_value(raw: &str, ty: &str) -> String {
    match ty.to_lowercase().as_str() {
        "integer" | "number" => {
            if raw.parse::<f64>().is_ok() {
                raw.to_owned()
            } else {
                "0".to_owned()
            }
        }
        "boolean" => {
            if raw.eq_ignore_ascii_case("true") || raw == "1" {
                "true".to_owned()
            } else {
                "false".to_owned()
            }
        }
        "array" => {
            if raw.starts_with('[') {
                raw.to_owned()
            } else {
                "[]".to_owned()
            }
        }
        "object" => {
            if raw.starts_with('{') {
                raw.to_owned()
            } else {
                "{}".to_owned()
            }
        }
        _ => format!("\"{}\"", escape(raw)),
    }
}

fn default_value(ty: &str) -> String {
    match ty.to_lowercase().as_str() {
        "integer" | "number" => "0".to_owned(),
        "boolean" => "false".to_owned(),
        "array" => "[]".to_owned(),
        "object" => "{}".to_owned(),
        _ => "\"\"".to_owned(),
    }
}

fn build_arguments(spec: &ToolSpec, prompt: &str) -> String {
    if let Some(json) = find_call_json(prompt, &spec.name) {
        return json;
    }
    let pairs: Vec<String> = spec
        .props
        .iter()
        .map(|(name, ty)| {
            let value = extract_field(prompt, name)
                .map_or_else(|| default_value(ty), |raw| typed_value(&raw, ty));
            format!("\"{}\":{}", escape(name), value)
        })
        .collect();
    format!("{{{}}}", pairs.join(","))
}

pub(super) fn maybe_tool_call(root: &Json, prompt: &str) -> Option<ToolCall> {
    let specs = parse_tools(root);
    let spec = select_tool(&specs, prompt)?;
    Some(ToolCall {
        name: spec.name.clone(),
        arguments: build_arguments(spec, prompt),
    })
}

fn content_text(value: &Json) -> Option<String> {
    match value {
        Json::Str(text) => Some(text.clone()),
        Json::Arr(parts) => {
            let mut out = String::new();
            for part in parts {
                if let Some(text) = part.get("text").and_then(Json::as_str) {
                    out.push_str(text);
                } else if let Json::Str(text) = part {
                    out.push_str(text);
                }
            }
            Some(out)
        }
        _ => None,
    }
}

pub(super) fn last_tool_result(root: &Json) -> Option<String> {
    let messages = root.get("messages")?.as_array()?;
    let last = messages.last()?;
    if last.get("role").and_then(Json::as_str) != Some("tool") {
        return None;
    }
    last.get("content").and_then(content_text)
}

#[cfg(test)]
#[path = "neuro_serve_tools_tests.rs"]
mod tests;
