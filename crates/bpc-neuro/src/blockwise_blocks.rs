use crate::neuro_agent::AgentTask;
use crate::neuro_agent_codegen_common::header_line;

pub(super) const BLOCKWISE_MAX_BLOCKS: usize = 6;

pub(super) fn extract_body(source: &str) -> Option<String> {
    let fn_pos = source.find("fn ")?;
    let rest = source.get(fn_pos..)?;
    let open = rest.find('{')?;
    let mut depth = 0_i32;
    let mut start = None;
    let mut end = None;
    for (offset, ch) in rest.char_indices().skip(open) {
        if ch == '{' {
            depth += 1;
            if start.is_none() {
                start = Some(offset + 1);
            }
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                end = Some(offset);
                break;
            }
        }
    }
    let start = start?;
    let end = end?;
    rest.get(start..end).map(str::to_owned)
}

fn brace_delta(line: &str) -> i32 {
    let mut delta = 0_i32;
    for ch in line.chars() {
        if ch == '{' {
            delta += 1;
        } else if ch == '}' {
            delta -= 1;
        }
    }
    delta
}

pub(super) fn split_blocks(body: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current = Vec::new();
    let mut depth = 0_i32;
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        depth += brace_delta(trimmed);
        current.push(trimmed.to_owned());
        if depth <= 0 && (trimmed.ends_with(';') || trimmed.ends_with('}')) {
            blocks.push(current.join("\n"));
            current.clear();
            depth = 0;
        }
    }
    if !current.is_empty() {
        blocks.push(current.join("\n"));
    }
    blocks
}

pub(super) fn wrap(task: &AgentTask, blocks: &[String], placeholder: bool) -> String {
    let header = header_line(task);
    let mut out = String::new();
    out.push_str(&header);
    out.push_str(" {\n");
    for block in blocks {
        for line in block.lines() {
            out.push_str("    ");
            out.push_str(line);
            out.push('\n');
        }
    }
    if placeholder {
        out.push_str("    loop {}\n");
    }
    out.push_str("}\n");
    out
}

pub(super) fn choose_block(source: &str, index: usize, previous: Option<&str>) -> Option<String> {
    let body = extract_body(source)?;
    let blocks = split_blocks(&body);
    if blocks.is_empty() {
        return None;
    }
    let candidate = blocks.get(index).or_else(|| blocks.last()).cloned()?;
    if previous.is_some_and(|last| last == candidate) {
        return blocks
            .iter()
            .rev()
            .find(|block| previous != Some(block.as_str()))
            .cloned();
    }
    Some(candidate)
}

pub(super) fn prompt_for(
    task_text: &str,
    index: usize,
    prefix: &[String],
    last_error: &str,
) -> String {
    let mut prompt = format!(
        "{task_text}\nGenerate only logical block {} of at most {} for this Rust function. Return the complete function with verified blocks unchanged, then the next block. Do not skip the next block.",
        index.saturating_add(1),
        BLOCKWISE_MAX_BLOCKS
    );
    if !prefix.is_empty() {
        prompt.push_str("\nVerified blocks so far:\n");
        prompt.push_str(&prefix.join("\n"));
    }
    if !last_error.is_empty() {
        prompt.push_str("\nRustc diagnostics for the previous attempt:\n");
        prompt.push_str(last_error);
    }
    prompt
}
