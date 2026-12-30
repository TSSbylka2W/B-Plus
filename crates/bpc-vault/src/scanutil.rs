use std::fs;
use std::path::{Path, PathBuf};

const SKIP_DIRS: [&str; 5] = ["target", ".git", ".bpc", "node_modules", "fuzz"];

pub fn mask_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut quote = '\0';
    let mut escaped = false;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        if quote != '\0' {
            if ch == '\n' {
                quote = '\0';
                out.push('\n');
                continue;
            }
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                quote = '\0';
            }
            out.push(' ');
            continue;
        }
        if ch == '"' {
            quote = '"';
            out.push(' ');
            continue;
        }
        if ch == '\'' {
            let rest: String = chars.clone().take(4).collect();
            let mut rest_chars = rest.chars();
            let first = rest_chars.next();
            let second = rest_chars.next();
            let is_char = first == Some('\\') || (first.is_some() && second == Some('\''));
            if is_char {
                quote = '\'';
                out.push(' ');
                continue;
            }
        }
        out.push(ch);
    }
    out
}

pub fn collapse_ws(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(ch);
        }
    }
    let sized = if out.chars().count() > max_chars && max_chars > 3 {
        let clipped: String = out.chars().take(max_chars - 3).collect();
        format!("{}...", clipped.trim_end())
    } else {
        out
    };
    let mut compact = String::with_capacity(sized.len());
    for ch in sized.chars() {
        if ch == ' ' && matches!(compact.chars().last(), Some('(' | '[')) {
            continue;
        }
        if matches!(ch, ')' | ']') && compact.ends_with(' ') {
            compact.pop();
        }
        compact.push(ch);
    }
    compact
}

pub fn line_of(source: &str, needle: &str) -> Option<usize> {
    source
        .lines()
        .position(|line| line.contains(needle))
        .map(|index| index + 1)
}

pub fn collect_rs_files(directory: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .map_or_default(|value| value.to_string_lossy().into_owned());
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                continue;
            }
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn is_ident(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn enum_body_start(source: &str, enum_name: &str) -> Option<usize> {
    let needle = format!("enum {enum_name}");
    let mut offset = 0_usize;
    while let Some(found) = source.get(offset..)?.find("enum ") {
        let start = offset + found;
        let tail = source.get(start..)?;
        if let Some(after) = tail.strip_prefix(&needle) {
            let boundary = after.chars().next().is_none_or(|ch| !is_ident(ch));
            if boundary {
                let brace = start + tail.find('{')?;
                return Some(brace);
            }
        }
        offset = start + 5;
    }
    None
}

pub fn extract_enum_variants(source: &str, enum_name: &str) -> Vec<(String, usize)> {
    let Some(start) = enum_body_start(source, enum_name) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut depth = 0_i32;
    let mut paren = 0_i32;
    let mut expect = false;
    let chars: Vec<(usize, char)> = source
        .char_indices()
        .skip_while(|(i, _)| *i < start)
        .collect();
    let mut cursor = 0_usize;
    while cursor < chars.len() {
        let (offset, ch) = chars[cursor];
        cursor += 1;
        if ch == '#' && depth == 1 && expect {
            while cursor < chars.len() && chars[cursor].1 != ']' {
                cursor += 1;
            }
            cursor = cursor.saturating_add(1);
            continue;
        }
        if ch == '{' {
            depth += 1;
            expect = depth == 1;
            continue;
        }
        if ch == '}' {
            if depth == 1 {
                break;
            }
            depth -= 1;
            continue;
        }
        if ch == '(' {
            paren += 1;
            continue;
        }
        if ch == ')' {
            paren -= 1;
            continue;
        }
        if depth != 1 {
            continue;
        }
        if ch == ',' && paren == 0 {
            expect = true;
            continue;
        }
        if !expect || !(ch.is_ascii_alphabetic() || ch == '_') {
            continue;
        }
        while cursor < chars.len() && is_ident(chars[cursor].1) {
            cursor += 1;
        }
        let end_offset = chars
            .get(cursor)
            .map_or_else(|| source.len(), |(index, _)| *index);
        if let Some(name) = source.get(offset..end_offset) {
            let line = source
                .get(..offset)
                .map_or(1, |head| head.matches('\n').count() + 1);
            if !matches!(name, "pub" | "struct" | "enum" | "fn" | "const" | "type") {
                out.push((name.to_owned(), line));
            }
        }
        expect = false;
    }
    out
}
