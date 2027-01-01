use crate::callscan::fn_name_from_signature;
use crate::text::{clip_chars, occurrences};
use crate::tree::TreeEntry;
use crate::treebody::{MAX_FUNCTION_LINES, MAX_RANGE_LINES, signature_range};
use std::fs;
use std::path::Path;

const MAX_PRIMARY_SIGS: usize = 8;
const MAX_TYPE_NAME: usize = 300;
const MAX_PATH_CODE: usize = 2;
const MAX_CODE_CHARS: usize = 5200;
const MAX_BODY_CHARS: usize = 4600;

pub fn append_line(out: &mut String, line: &str, limit: usize) {
    if out.chars().count() >= limit {
        return;
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(&clip_chars(
        line,
        limit.saturating_sub(out.chars().count()).max(1),
    ));
}

fn type_name(signature: &str) -> Option<String> {
    for keyword in ["struct ", "enum "] {
        let Some(position) = signature.find(keyword) else {
            continue;
        };
        let rest = signature.get(position + keyword.len()..)?;
        let end = rest
            .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
            .unwrap_or(rest.len());
        let name = rest.get(..end).unwrap_or("");
        if !name.is_empty() {
            return Some(name.to_owned());
        }
    }
    None
}

fn signature_name(signature: &str) -> Option<String> {
    fn_name_from_signature(signature).or_else(|| type_name(signature))
}

pub fn signature_symbol(signature: &str) -> Option<String> {
    signature_name(signature)
}

fn score_signature(signature: &str, target_lower: &str, tokens: &[String]) -> usize {
    let header = signature
        .split_once(' ')
        .map_or(signature, |(_, text)| text);
    let lower = header.to_lowercase();
    let mut score = 0_usize;
    if let Some(name) = signature_name(header) {
        let name_lower = name.to_lowercase();
        if name_lower == target_lower {
            score += 1000;
        } else if name_lower.chars().count() >= 3 && target_lower.contains(&name_lower) {
            score += 60;
        }
    }
    if target_lower.chars().count() >= 3 && lower.contains(target_lower) {
        score += 100;
    }
    for token in tokens {
        if token.chars().count() >= 3 && lower.contains(token.as_str()) {
            score += 8;
        }
    }
    score
}

fn ordered_signatures(entry: &TreeEntry, target: &str) -> Vec<(usize, usize)> {
    let target_lower = target.trim().to_lowercase();
    let tokens: Vec<String> = occurrences(target)
        .into_iter()
        .filter(|token| token.chars().count() >= 3)
        .collect();
    let mut scored: Vec<(usize, usize)> = entry
        .signatures
        .iter()
        .enumerate()
        .map(|(index, signature)| (index, score_signature(signature, &target_lower, &tokens)))
        .collect();
    scored.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    scored
}

fn long_hint(entry: &TreeEntry, signature: &str, body: &str) -> Option<String> {
    if !body.is_empty() || !signature.contains("fn ") {
        return None;
    }
    let (start, end) = signature_range(signature)?;
    let total = end.saturating_sub(start).saturating_add(1);
    if total <= MAX_FUNCTION_LINES {
        return None;
    }
    let chunk_end = start.saturating_add(MAX_RANGE_LINES - 1).min(end);
    Some(format!(
        "long: {total} lines; mem7d_file(\"{}\", lines=\"{start}..{chunk_end}\")",
        entry.path
    ))
}

fn code_hint(entry: &TreeEntry, signature: &str) -> Option<String> {
    let (start, end) = signature_range(signature)?;
    let chunk_end = start.saturating_add(MAX_RANGE_LINES - 1).min(end);
    Some(format!(
        "more code: mem7d_file(\"{}\", lines=\"{start}..{chunk_end}\")",
        entry.path
    ))
}

fn source_span(source: &[String], start: usize, end: usize, max_chars: usize) -> String {
    let last = end.min(source.len());
    let mut out = String::new();
    for (index, line) in source
        .iter()
        .enumerate()
        .take(last)
        .skip(start.saturating_sub(1))
    {
        if !out.is_empty() {
            out.push('\n');
        }
        let rendered = format!("L{}: {line}", index + 1);
        out.push_str(&rendered);
        if out.chars().count() >= max_chars {
            break;
        }
    }
    clip_chars(&out, max_chars)
}

pub fn read_source_lines(root: &Path, path: &str) -> Vec<String> {
    let Ok(text) = fs::read_to_string(root.join(path)) else {
        return Vec::new();
    };
    text.lines().map(str::to_owned).collect()
}

pub fn split_target_line(raw: &str) -> (&str, Option<usize>) {
    if let Some((left, right)) = raw.rsplit_once(':')
        && let Ok(line) = right.parse::<usize>()
    {
        return (left, Some(line));
    }
    (raw, None)
}

pub fn append_line_target(
    out: &mut String,
    entry: &TreeEntry,
    line_no: usize,
    source: &[String],
    limit: usize,
) -> bool {
    if source.is_empty() || line_no == 0 || line_no > source.len() {
        return false;
    }
    append_line(
        out,
        &format!(
            "TARGET {} [lines={}] at line {line_no}",
            entry.path, entry.lines
        ),
        limit,
    );
    if !entry.imports.is_empty() {
        append_line(
            out,
            &format!("imports: {}", clip_chars(&entry.imports, 220)),
            limit,
        );
    }
    if let Some(signature) = entry.signatures.iter().find(|signature| {
        signature_range(signature).is_some_and(|(start, end)| line_no >= start && line_no <= end)
    }) {
        append_line(
            out,
            &format!("sig: {}", clip_chars(signature, MAX_TYPE_NAME)),
            limit,
        );
    }
    let start = line_no.saturating_sub(10).max(1);
    let end = line_no.saturating_add(10).min(source.len());
    append_line(out, &format!("lines {start}..{end}:"), limit);
    let block = source_span(source, start, end, MAX_CODE_CHARS);
    append_line(out, &block, limit);
    true
}

pub fn append_primary(
    out: &mut String,
    entry: &TreeEntry,
    target: &str,
    limit: usize,
    source: &[String],
) {
    append_line(
        out,
        &format!("TARGET {} [lines={}]", entry.path, entry.lines),
        limit,
    );
    if !entry.imports.is_empty() {
        append_line(
            out,
            &format!("imports: {}", clip_chars(&entry.imports, 220)),
            limit,
        );
    }
    let ordered = ordered_signatures(entry, target);
    let has_match = ordered.first().is_some_and(|(_, score)| *score > 0);
    let trimmed = target.trim();
    let has_definition = ordered.iter().any(|(index, _)| {
        entry
            .signatures
            .get(*index)
            .and_then(|signature| signature_symbol(signature))
            .is_some_and(|name| name.eq_ignore_ascii_case(trimmed))
    });
    let mut code_chars = 0_usize;
    let mut code_shown = 0_usize;
    let mut printed = 0_usize;
    for (index, score) in ordered {
        if printed >= MAX_PRIMARY_SIGS {
            break;
        }
        let Some(signature) = entry.signatures.get(index) else {
            continue;
        };
        append_line(
            out,
            &format!("sig: {}", clip_chars(signature, MAX_TYPE_NAME)),
            limit,
        );
        printed += 1;
        let body = entry.bodies.get(index).map_or("", String::as_str);
        let exact =
            signature_symbol(signature).is_some_and(|name| name.eq_ignore_ascii_case(trimmed));
        let want_code = if has_definition {
            exact
        } else if has_match {
            score > 0
        } else {
            code_shown < MAX_PATH_CODE
        };
        if want_code
            && !source.is_empty()
            && code_chars < MAX_CODE_CHARS
            && let Some((start, end)) = signature_range(signature)
        {
            let room = MAX_CODE_CHARS - code_chars;
            let block = source_span(source, start, end, room);
            if !block.is_empty() {
                append_line(out, "code:", limit);
                append_line(out, &block, limit);
                code_chars += block.chars().count();
                code_shown += 1;
                if block.chars().count() >= room
                    && let Some(hint) = code_hint(entry, signature)
                {
                    append_line(out, &hint, limit);
                }
                continue;
            }
        }
        if want_code && !body.is_empty() && code_chars < MAX_CODE_CHARS {
            let room = MAX_CODE_CHARS - code_chars;
            let clipped = clip_chars(body, room.min(MAX_BODY_CHARS));
            append_line(out, "code:", limit);
            append_line(out, &clipped, limit);
            code_chars += clipped.chars().count();
            code_shown += 1;
        } else if let Some(hint) = long_hint(entry, signature, body) {
            append_line(out, &hint, limit);
        } else if want_code
            && !body.is_empty()
            && let Some(hint) = code_hint(entry, signature)
        {
            append_line(out, &hint, limit);
        }
    }
    if entry.signatures.len() > MAX_PRIMARY_SIGS {
        append_line(
            out,
            &format!("sig_more: {}", entry.signatures.len() - MAX_PRIMARY_SIGS),
            limit,
        );
    }
}
