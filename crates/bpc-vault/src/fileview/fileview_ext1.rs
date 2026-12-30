use super::*;
pub fn file_briefing_mode(
    root: &Path,
    requested: &str,
    focus: Option<&str>,
    range_raw: Option<&str>,
    mode: Option<&str>,
) -> Result<String, String> {
    let (full, relative) = resolve_file(root, requested)?;
    let source =
        fs::read_to_string(&full).map_err(|error| format!("cannot read `{relative}`: {error}"))?;
    let lines: Vec<&str> = source.lines().collect();
    let imports = extract_imports(&source);
    let signatures = extract_signature_spans(&source);
    let outline = mode.is_some_and(|value| value.trim().eq_ignore_ascii_case("outline"))
        || focus.is_some_and(|value| value.trim().eq_ignore_ascii_case("outline"));
    let range = match range_raw {
        Some(raw) if !raw.trim().is_empty() => Some(
            parse_line_range(raw)
                .ok_or_else(|| format!("invalid line range `{raw}` (expected e.g. 12..28)"))?,
        ),
        _ => None,
    };
    let mut out = String::new();
    let line_count = source.lines().count();
    let _ = writeln!(out, "FILE {relative} [lines={line_count}]");
    append_header_warnings(&mut out, &relative, line_count, &source, &signatures);
    let import_text = if imports.is_empty() {
        "-".to_owned()
    } else {
        imports.join(" ")
    };
    let _ = writeln!(out, "imports: {}", clip_chars(&import_text, 420));
    if outline {
        let _ = writeln!(out, "outline ({}):", signatures.len());
        for line in signature_block(&signatures) {
            let _ = writeln!(out, "{line}");
        }
        if let Some(example) = example_call(&lines, &signatures) {
            let _ = writeln!(out, "example: {example}");
        }
        append_test_lines(&mut out, root, &signatures);
        return Ok(clip_chars(&out, RANGE_LIMIT_CHARS));
    }
    if let Some((start, end)) = range {
        let capped_end = end.min(start.saturating_add(MAX_RANGE_LINES - 1));
        let _ = writeln!(out, "lines {start}..{capped_end}:");
        let block = numbered_range(&lines, start, capped_end);
        if !block.is_empty() {
            let _ = writeln!(out, "{block}");
        }
        if capped_end < end {
            let _ = writeln!(out, "(capped to {MAX_RANGE_LINES} lines)");
        }
        return Ok(clip_chars(&out, RANGE_LIMIT_CHARS));
    }
    let _ = writeln!(out, "signatures ({}):", signatures.len());
    for line in signature_block(&signatures) {
        let _ = writeln!(out, "{line}");
    }
    if let Some(example) = example_call(&lines, &signatures) {
        let _ = writeln!(out, "example: {example}");
    }
    append_test_lines(&mut out, root, &signatures);
    if let Some(span) = focus.and_then(|value| focus_span(&signatures, value)) {
        let capped_end = span
            .end
            .min(span.start.saturating_add(MAX_FOCUS_LINES - 1))
            .min(lines.len());
        let _ = writeln!(out, "focus L{}..{}:", span.start, capped_end);
        let block = numbered_range(&lines, span.start, capped_end);
        if !block.is_empty() {
            let _ = writeln!(out, "{block}");
        }
    } else {
        let last = lines.len().min(MAX_SOURCE_LINES);
        let _ = writeln!(out, "source L1..{last}:");
        let block = numbered_range(&lines, 1, last);
        if !block.is_empty() {
            let _ = writeln!(out, "{block}");
        }
        if last < lines.len() {
            let next_start = last + 1;
            let next_end = next_start
                .saturating_add(MAX_RANGE_LINES - 1)
                .min(lines.len());
            let _ = writeln!(
                out,
                "continue: mem7d_file(\"{relative}\", lines=\"{next_start}..{next_end}\") (file has {} lines)",
                lines.len()
            );
        }
    }
    Ok(clip_chars(&out, FILE_LIMIT_CHARS))
}
