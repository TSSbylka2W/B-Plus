use crate::briefing_notes::recent_lines;
use crate::model::Vault;
use crate::text::clip_chars;

pub fn append_line(out: &mut String, line: &str, limit: usize) {
    let added = usize::from(!out.is_empty());
    if out.chars().count() + added + line.chars().count() <= limit {
        if added == 1 {
            out.push('\n');
        }
        out.push_str(line);
    }
}

pub fn append_recent(out: &mut String, vault: &Vault, limit: usize) {
    let recent = recent_lines(vault, 2);
    if recent.is_empty() {
        return;
    }
    append_line(out, "RECENT:", limit);
    for line in &recent {
        append_line(out, line, limit);
    }
}

pub fn append_postmortems(out: &mut String, postmortems: &[(usize, String)], limit: usize) {
    append_line(out, "POSTMORTEM:", limit);
    let reserve = 190_usize;
    let mut saw = false;
    for (index, (_, summary)) in postmortems.iter().enumerate() {
        let room = limit.saturating_sub(out.chars().count() + reserve + 2);
        if room < 24 {
            break;
        }
        let line = format!("- {summary}");
        let cap = if index == 0 { 560 } else { 300 };
        let display = if line.chars().count() <= room {
            line
        } else {
            clip_chars(&line, room.min(cap))
        };
        append_line(out, &display, limit);
        saw = true;
    }
    if !saw && out.chars().count() + 90 < limit {
        append_line(out, "- no matching postmortem yet", limit);
    }
}

pub fn append_tail(
    out: &mut String,
    template: Option<String>,
    top_path: Option<String>,
    limit: usize,
) {
    if let Some(snippet) = template {
        let line = format!("TEMPLATE: {snippet}");
        if out.chars().count() + line.chars().count() + 70 <= limit {
            append_line(out, &line, limit);
        }
    }
    if let Some(path) = top_path {
        let hint = format!(
            "NEXT: mem7d_file(\"{path}\") numbered source/focus/outline; mem7d_context(\"sym\"); mem7d_search(\"literal\") replace Read/grep."
        );
        if out.chars().count() + hint.chars().count() < limit {
            append_line(out, &hint, limit);
        }
    }
}
