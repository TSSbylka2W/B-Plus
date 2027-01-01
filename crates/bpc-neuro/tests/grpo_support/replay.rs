use bpc_neuro::brain_model::BrainModel;
use bpc_neuro::code_tokenizer::CodeTokenizer;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn snowball_dir() -> PathBuf {
    std::env::var("BPC_SNOWBALL_DIR").map_or_else(
        |_| PathBuf::from("R:/bpc-snowball"),
        PathBuf::from,
    )
}

pub fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

pub fn string_field(line: &str, key: &str) -> Option<String> {
    let marker = format!("\"{key}\":\"");
    let start = line.find(&marker)?.saturating_add(marker.len());
    let mut out = String::new();
    let mut escaped = false;
    for character in line.get(start..)?.chars() {
        if escaped {
            out.push(match character {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '"' => '"',
                '\\' => '\\',
                other => other,
            });
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '"' {
            return Some(out);
        } else {
            out.push(character);
        }
    }
    None
}

fn append_lines(path: &Path, lines: &[String]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        for line in lines {
            let _ = writeln!(file, "{line}");
        }
    }
}

pub fn record_win(
    dir: &Path,
    round: usize,
    task: &str,
    origin: &str,
    prompt: &str,
    source: &str,
) {
    let line = format!(
        "{{\"round\":{round},\"task\":\"{}\",\"origin\":\"{}\",\"prompt\":\"{}\",\"source\":\"{}\"}}",
        json_escape(task),
        json_escape(origin),
        json_escape(prompt),
        json_escape(source)
    );
    append_lines(&dir.join("replay_wins.jsonl"), &[line]);
}

pub fn frontier_mutations(dir: &Path, round: usize, task: &str, source: &str) {
    let trimmed = source.trim_end();
    let body = trimmed.strip_suffix('}').unwrap_or(trimmed);
    let lines: Vec<String> = (0..8_usize)
        .map(|index| {
            let mutated = format!("{body}let frontier_{index}: i64 = {index} + {index}\n}}\n");
            format!(
                "{{\"round\":{round},\"parent\":\"{}\",\"mutation\":{index},\"source\":\"{}\"}}",
                json_escape(task),
                json_escape(&mutated)
            )
        })
        .collect();
    append_lines(&dir.join("frontier.jsonl"), &lines);
}

pub fn load_unique_wins(path: &Path) -> Vec<(String, String)> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let Some(prompt) = string_field(line, "prompt") else {
            continue;
        };
        let Some(source) = string_field(line, "source") else {
            continue;
        };
        if let Some(slot) = out.iter_mut().find(|item| item.0 == prompt) {
            slot.1 = source;
        } else {
            out.push((prompt, source));
        }
    }
    out
}

pub fn replay_window() -> usize {
    std::env::var("BPC_GRPO_REPLAY_MAX")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .map_or(16, |value| value.clamp(4, 512))
}

pub fn replay_all(
    dir: &Path,
    brain: &mut BrainModel,
    tokenizer: &CodeTokenizer,
    steps: usize,
) -> (usize, usize) {
    let mut pairs = load_unique_wins(&dir.join("replay_wins.jsonl"));
    if pairs.is_empty() {
        return (0, 0);
    }
    let window = replay_window();
    if pairs.len() > window {
        pairs.drain(0..pairs.len() - window);
    }
    let report = bpc_neuro::online_distill::distill_batch(&pairs, brain, tokenizer, steps);
    let updates = report.teacher_updates.saturating_add(report.stdp_updates);
    (pairs.len(), updates)
}

#[cfg(test)]
mod tests {
    use super::string_field;

    #[test]
    fn parses_escaped_json_field() {
        let line = "{\"round\":3,\"task\":\"prim0\",\"prompt\":\"a\\nb\",\"source\":\"x\\\"y\"}";
        assert_eq!(string_field(line, "prompt").as_deref(), Some("a\nb"));
        assert_eq!(string_field(line, "source").as_deref(), Some("x\"y"));
        assert_eq!(string_field(line, "task").as_deref(), Some("prim0"));
    }
}
