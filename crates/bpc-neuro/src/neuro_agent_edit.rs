use crate::decoder_guard::parse_contract;
use crate::neuro_agent::{AgentTask, EditMode};
use crate::verify_pool_types::CodeLanguage;
use std::path::Path;

fn function_name(task: &AgentTask) -> String {
    let contract = parse_contract(&task.signature);
    if contract.name.is_empty() {
        "solution".to_owned()
    } else {
        contract.name
    }
}

fn bplus_function_span(base: &str, file: &str, name: &str) -> Option<(usize, usize)> {
    let program = bpc_parser::parse_program(base, file).ok()?;
    program.items().iter().find_map(|item| {
        let bpc_parser::ast::ItemKind::Function(function) = &item.kind else {
            return None;
        };
        if function.name != name {
            return None;
        }
        let start = usize::try_from(item.span.start()).ok()?;
        let end = usize::try_from(item.span.end()).ok()?;
        Some((start, end))
    })
}

fn ident_end(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_') {
        index = index.saturating_add(1);
    }
    index
}

fn skip_ws(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index = index.saturating_add(1);
    }
    index
}

fn match_brace(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0_usize;
    let mut index = open;
    let mut quote: Option<u8> = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quote {
            if byte == b'\\' {
                index = index.saturating_add(2);
                continue;
            }
            if byte == active {
                quote = None;
            }
            index = index.saturating_add(1);
            continue;
        }
        if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'{' {
            depth = depth.saturating_add(1);
        } else if byte == b'}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(index.saturating_add(1));
            }
        }
        index = index.saturating_add(1);
    }
    None
}

fn include_pub(source: &str, fn_start: usize) -> usize {
    let line_start = source
        .get(..fn_start)
        .and_then(|prefix| prefix.rfind('\n'))
        .map_or(0, |index| index.saturating_add(1));
    let prefix = source.get(line_start..fn_start).unwrap_or("").trim();
    if prefix.is_empty() {
        return fn_start;
    }
    if prefix == "pub" || prefix.starts_with("pub(") || prefix.starts_with("pub ") {
        return line_start;
    }
    fn_start
}

fn rust_function_span(source: &str, name: &str) -> Option<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut index = 0_usize;
    while index + 3 <= bytes.len() {
        let is_fn = bytes.get(index..index + 3) == Some(b"fn ");
        let boundary =
            index == 0 || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_');
        if is_fn && boundary {
            let start = skip_ws(bytes, index.saturating_add(3));
            let end = ident_end(bytes, start);
            if source.get(start..end) == Some(name) {
                let open = source.get(end..)?.find('{')? + end;
                let close = match_brace(source, open)?;
                return Some((include_pub(source, index), close));
            }
        }
        index = index.saturating_add(1);
    }
    None
}

fn function_span(
    code: &str,
    language: CodeLanguage,
    file: &str,
    name: &str,
) -> Option<(usize, usize)> {
    match language {
        CodeLanguage::BPlus => bplus_function_span(code, file, name),
        CodeLanguage::Rust => rust_function_span(code, name),
    }
}

fn const_name(line: &str) -> Option<&str> {
    let rest = line.trim().strip_prefix("const ")?;
    let end = rest
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .unwrap_or(rest.len());
    let name = rest.get(..end)?;
    (!name.is_empty()).then_some(name)
}

fn strip_duplicate_consts(generated: &str, outside: &str) -> String {
    let existing: Vec<&str> = outside.lines().filter_map(const_name).collect();
    if existing.is_empty() {
        return generated.to_owned();
    }
    let mut out = Vec::new();
    for line in generated.lines() {
        if let Some(name) = const_name(line)
            && existing.contains(&name)
        {
            continue;
        }
        out.push(line);
    }
    let mut text = out.join("\n");
    if generated.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn splice(base: &str, start: usize, end: usize, replacement: &str) -> String {
    let mut out = base.get(..start).unwrap_or("").to_owned();
    out.push_str(replacement);
    out.push_str(base.get(end..).unwrap_or(""));
    out
}

fn append_fn(base: &str, generated: &str) -> String {
    let mut out = base.to_owned();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        if !out.ends_with("\n\n") {
            out.push('\n');
        }
    }
    out.push_str(generated.trim_start());
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn replace_span(base: &str, generated: &str, start: usize, end: usize) -> String {
    let outside = format!(
        "{}{}",
        base.get(..start).unwrap_or(""),
        base.get(end..).unwrap_or("")
    );
    let replacement = strip_duplicate_consts(generated, &outside);
    splice(base, start, end, replacement.trim_start())
}

pub fn apply_edit(base: &str, task: &AgentTask, generated: &str) -> String {
    match task.edit_mode {
        EditMode::Create => generated.to_owned(),
        EditMode::InsertFn => append_fn(base, generated),
        EditMode::ReplaceFn => {
            let name = function_name(task);
            let Some((start, end)) = function_span(base, task.language, &task.target_file, &name)
            else {
                return base.to_owned();
            };
            replace_span(base, generated, start, end)
        }
        EditMode::PatchSpan => {
            if let (Some(start), Some(end)) = (task.patch_start, task.patch_end) {
                let start = usize::try_from(start).unwrap_or(0).min(base.len());
                let end = usize::try_from(end)
                    .unwrap_or(start)
                    .max(start)
                    .min(base.len());
                if base.is_char_boundary(start) && base.is_char_boundary(end) {
                    return replace_span(base, generated, start, end);
                }
                return base.to_owned();
            }
            let name = function_name(task);
            let Some((start, end)) = function_span(base, task.language, &task.target_file, &name)
            else {
                return base.to_owned();
            };
            replace_span(base, generated, start, end)
        }
    }
}

pub fn read_edit_base(root: &Path, task: &AgentTask) -> Option<String> {
    if task.edit_mode == EditMode::Create {
        return None;
    }
    let path = if Path::new(&task.target_file).is_absolute() {
        Path::new(&task.target_file).to_path_buf()
    } else {
        root.join(&task.target_file)
    };
    std::fs::read_to_string(path).ok()
}

pub fn module_preserved(base: &str, edited: &str, old_span: Option<(usize, usize)>) -> bool {
    if old_span.is_none() {
        return edited.len() >= base.len() && edited.starts_with(base.trim_end());
    }
    let Some((start, end)) = old_span else {
        return false;
    };
    let prefix = base.get(..start).unwrap_or("");
    let suffix = base.get(end..).unwrap_or("");
    edited.starts_with(prefix) && edited.ends_with(suffix)
}
