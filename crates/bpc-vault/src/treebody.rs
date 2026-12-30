use crate::scanutil::mask_line;
use crate::sigscan::SignatureSpan;
use std::fmt::Write as _;

pub const MAX_FUNCTION_LINES: usize = 35;
pub const MAX_RANGE_LINES: usize = 40;
pub const BODIES_MARKER: &str = "\u{1d}bodies: ";
const LINE_SEP: char = '\u{1f}';
const RECORD_SEP: char = '\u{1e}';
const MARKER_SEP: char = '\u{1d}';

fn keyword_kind(text: &str) -> u8 {
    let masked = mask_line(text);
    let found = [("fn ", 0_u8), ("struct ", 1), ("enum ", 2)]
        .into_iter()
        .filter_map(|(needle, kind)| masked.find(needle).map(|position| (position, kind)))
        .min_by_key(|(position, _)| *position);
    found.map_or(0, |(_, kind)| kind)
}

fn numbered_span(lines: &[&str], start: usize, end: usize) -> String {
    let mut out = String::new();
    if start == 0 || end < start {
        return out;
    }
    let last = end.min(lines.len());
    for line_no in start..=last {
        let Some(raw) = lines.get(line_no - 1) else {
            continue;
        };
        if raw.trim().is_empty() {
            continue;
        }
        let clean = raw.replace(
            |ch: char| [LINE_SEP, RECORD_SEP, MARKER_SEP].contains(&ch),
            " ",
        );
        if !out.is_empty() {
            out.push('\n');
        }
        let _ = write!(out, "L{line_no}: {clean}");
    }
    out
}

pub fn extract_bodies(lines: &[&str], spans: &[SignatureSpan]) -> Vec<String> {
    spans
        .iter()
        .map(|span| {
            let kind = keyword_kind(&span.text);
            let total = span.end.saturating_sub(span.start).saturating_add(1);
            if kind == 0 && total > MAX_FUNCTION_LINES {
                return String::new();
            }
            numbered_span(lines, span.start, span.end)
        })
        .collect()
}

pub fn encode_bodies(bodies: &[String]) -> String {
    let mut records = Vec::new();
    for (index, body) in bodies.iter().enumerate() {
        if body.is_empty() {
            continue;
        }
        let compact = body.replace('\n', "\u{1f}");
        records.push(format!("{index}\t{compact}"));
    }
    records.join("\u{1e}")
}

pub fn decode_bodies(raw: &str, signatures: usize) -> Vec<String> {
    let mut bodies = vec![String::new(); signatures];
    if raw.trim().is_empty() {
        return bodies;
    }
    for record in raw.split(RECORD_SEP) {
        let Some((index_raw, text)) = record.split_once('\t') else {
            continue;
        };
        let Ok(index) = index_raw.trim().parse::<usize>() else {
            continue;
        };
        if let Some(slot) = bodies.get_mut(index) {
            *slot = text.replace(LINE_SEP, "\n");
        }
    }
    bodies
}

pub fn signature_range(signature: &str) -> Option<(usize, usize)> {
    let rest = signature.strip_prefix('L')?;
    let (range, _) = rest.split_once(' ')?;
    let (start, end) = range.split_once("..")?;
    Some((start.parse().ok()?, end.parse().ok()?))
}
