use bpc_diagnostics::{ByteSpan, Diagnostic, Edit, Fix, FixSafety, Severity, Stage};

#[derive(Clone, Copy)]
struct Line {
    start: usize,
    content_end: usize,
    end: usize,
}

fn split_lines(source: &str) -> Vec<Line> {
    let bytes = source.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0_usize;
    while start < bytes.len() {
        let mut end = start;
        while end < bytes.len() && bytes[end] != b'\n' {
            end += 1;
        }
        let next = if end < bytes.len() { end + 1 } else { end };
        let content_end = if end > start && bytes[end - 1] == b'\r' {
            end - 1
        } else {
            end
        };
        lines.push(Line {
            start,
            content_end,
            end: next,
        });
        start = next;
    }
    lines
}

fn is_blank(source: &str, line: Line) -> bool {
    source[line.start..line.content_end]
        .bytes()
        .all(|byte| byte == b' ' || byte == b'\t')
}

fn closes_block(source: &str, line: Line) -> bool {
    source[line.start..line.content_end]
        .trim_start_matches([' ', '\t'])
        .starts_with('}')
}

fn push_diagnostic(
    file: &str,
    out: &mut Vec<Diagnostic>,
    span: ByteSpan,
    message: &str,
    help: &str,
    title: &str,
    edit: Edit,
) {
    let Ok(fix) = Fix::try_new(title, FixSafety::Safe, vec![edit]) else {
        return;
    };
    if let Ok(diagnostic) = Diagnostic::try_new(
        "E0562",
        Severity::Error,
        Stage::Frontend,
        message.to_owned(),
    ) {
        out.push(
            diagnostic
                .with_file(file.to_owned())
                .with_span(span)
                .with_help(help)
                .with_fix(fix),
        );
    }
}

pub fn check_source(source: &str, file: &str) -> Vec<Diagnostic> {
    let lines = split_lines(source);
    let mut out = Vec::new();
    let mut index = 0_usize;
    while index < lines.len() {
        if !is_blank(source, lines[index]) {
            index += 1;
            continue;
        }
        let run_start = index;
        while index < lines.len() && is_blank(source, lines[index]) {
            index += 1;
        }
        let run_end = index;
        let span = ByteSpan::saturating_new(
            u32::try_from(lines[run_start].start).unwrap_or(u32::MAX),
            u32::try_from(lines[run_end - 1].end).unwrap_or(u32::MAX),
        );
        if run_end < lines.len() && closes_block(source, lines[run_end]) {
            let start = u32::try_from(lines[run_start].start).unwrap_or(u32::MAX);
            let end = u32::try_from(lines[run_end - 1].end).unwrap_or(u32::MAX);
            if let Ok(edit) = Edit::try_new(start, end, "") {
                push_diagnostic(
                    file,
                    &mut out,
                    span,
                    "blank line immediately before closing `}` is forbidden",
                    "remove the blank line before the closing brace",
                    "remove blank line before closing brace",
                    edit,
                );
            }
        } else if run_end - run_start >= 2 {
            let start = u32::try_from(lines[run_start + 1].start).unwrap_or(u32::MAX);
            let end = u32::try_from(lines[run_end - 1].end).unwrap_or(u32::MAX);
            if let Ok(edit) = Edit::try_new(start, end, "") {
                push_diagnostic(
                    file,
                    &mut out,
                    span,
                    "consecutive blank lines are forbidden; collapse them to a single blank line",
                    "keep at most one blank line in a row",
                    "collapse consecutive blank lines",
                    edit,
                );
            }
        }
    }
    out
}
