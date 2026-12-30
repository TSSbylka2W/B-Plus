use crate::scanutil::mask_line;
use crate::sigscan::extract_signature_spans;

const MAX_CALLS: usize = 10;
const SKIP_METHODS: [&str; 49] = [
    "clone",
    "to_owned",
    "to_string",
    "as_str",
    "as_ref",
    "as_mut",
    "iter",
    "into_iter",
    "enumerate",
    "filter",
    "filter_map",
    "map",
    "and_then",
    "or_else",
    "then",
    "first",
    "last",
    "get",
    "len",
    "is_empty",
    "contains",
    "starts_with",
    "ends_with",
    "push",
    "pop",
    "insert",
    "remove",
    "entry",
    "collect",
    "any",
    "all",
    "find",
    "fold",
    "count",
    "chars",
    "bytes",
    "extend",
    "append",
    "truncate",
    "join",
    "sort",
    "sort_by",
    "sort_by_key",
    "unwrap_or",
    "unwrap_or_default",
    "unwrap_or_else",
    "saturating_sub",
    "min",
    "max",
];
const SKIP: [&str; 27] = [
    "if", "else", "while", "for", "match", "return", "loop", "sizeof", "alignof", "fn", "let",
    "as", "in", "where", "impl", "struct", "enum", "trait", "use", "mod", "pub", "const", "static",
    "Some", "None", "Ok", "Err",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallSpan {
    pub name: String,
    pub line: usize,
    pub calls: Vec<String>,
    pub sites: Vec<(String, usize)>,
}

pub fn fn_name_from_signature(signature: &str) -> Option<String> {
    let keyword = signature.find("fn ")?;
    let head = signature.get(..keyword).unwrap_or("");
    if head.contains("struct ") || head.contains("enum ") {
        return None;
    }
    let rest = signature.get(keyword + 3..)?;
    let end = rest
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .unwrap_or(rest.len());
    let name = rest.get(..end)?;
    if name.is_empty() {
        None
    } else {
        Some(name.to_owned())
    }
}

pub fn signature_start(signature: &str) -> Option<usize> {
    let rest = signature.strip_prefix('L')?;
    let (left, _) = rest.split_once("..")?;
    left.parse::<usize>().ok()
}

fn parse_token(token: &str) -> (String, usize) {
    let trimmed = token.trim();
    let Some((name, line)) = trimmed.rsplit_once('@') else {
        return (trimmed.to_owned(), 0);
    };
    match line.parse::<usize>() {
        Ok(site) if !name.is_empty() => (name.to_owned(), site),
        _ => (trimmed.to_owned(), 0),
    }
}

pub fn parse_calls_text(text: &str) -> Vec<CallSpan> {
    let mut spans = Vec::new();
    for part in text.split(';') {
        let Some((head, tail)) = part.split_once('>') else {
            continue;
        };
        let Some((name, line)) = head.rsplit_once('@') else {
            continue;
        };
        let Ok(line) = line.parse::<usize>() else {
            continue;
        };
        let mut calls = Vec::new();
        let mut sites = Vec::new();
        for token in tail
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
        {
            let (callee, site) = parse_token(token);
            if !callee.is_empty() {
                if !calls.iter().any(|item| item == &callee) {
                    calls.push(callee.clone());
                }
                if site > 0 && !sites.iter().any(|(item, _)| item == &callee) {
                    sites.push((callee, site));
                }
            }
        }
        spans.push(CallSpan {
            name: name.trim().to_owned(),
            line,
            calls,
            sites,
        });
    }
    spans
}

fn scan_body(raw_body: &str, own: &str, base_line: usize) -> (Vec<String>, Vec<(String, usize)>) {
    let body = raw_body
        .split('\n')
        .map(mask_line)
        .collect::<Vec<String>>()
        .join("\n");
    let bytes = body.as_bytes();
    let mut calls = Vec::new();
    let mut sites = Vec::new();
    let mut index = 0_usize;
    while index < bytes.len() && calls.len() < MAX_CALLS {
        let byte = bytes.get(index).copied().unwrap_or_default();
        if !(byte.is_ascii_alphabetic() || byte == b'_') {
            index += 1;
            continue;
        }
        let start = index;
        index += 1;
        while let Some(next) = bytes.get(index).copied() {
            if next.is_ascii_alphanumeric() || next == b'_' {
                index += 1;
            } else {
                break;
            }
        }
        let Some(name) = body.get(start..index) else {
            continue;
        };
        let mut look = index;
        while bytes.get(look).is_some_and(u8::is_ascii_whitespace) {
            look += 1;
        }
        if bytes.get(look).copied() != Some(b'(') || name == own {
            continue;
        }
        if SKIP.contains(&name)
            || SKIP_METHODS.contains(&name)
            || !name.starts_with(|ch: char| ch.is_ascii_lowercase() || ch == '_')
        {
            continue;
        }
        let before = body.get(..start).unwrap_or_default().trim_end();
        if before.ends_with("::") {
            continue;
        }
        if !calls.iter().any(|item| item == name) {
            let line = base_line + body.get(..start).unwrap_or_default().matches('\n').count();
            calls.push(name.to_owned());
            sites.push((name.to_owned(), line));
        }
    }
    (calls, sites)
}

fn body_after_header(lines: &[&str], start: usize, end: usize) -> String {
    let mut opened = false;
    let mut body = String::new();
    for line in lines.iter().take(end).skip(start.saturating_sub(1)) {
        if !opened {
            if let Some(position) = line.find('{') {
                opened = true;
                if let Some(rest) = line.get(position + 1..) {
                    body.push_str(rest);
                    body.push('\n');
                }
            }
            continue;
        }
        body.push_str(line);
        body.push('\n');
    }
    body
}

pub fn extract_fn_calls(source: &str) -> Vec<CallSpan> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    for span in extract_signature_spans(source) {
        let Some(name) = fn_name_from_signature(&span.text) else {
            continue;
        };
        let body = body_after_header(&lines, span.start, span.end);
        if body.is_empty() {
            continue;
        }
        let (calls, sites) = scan_body(&body, &name, span.start);
        out.push(CallSpan {
            calls,
            sites,
            name,
            line: span.start,
        });
    }
    out
}
