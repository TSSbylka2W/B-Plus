use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_PAIR_LIMIT: usize = 500;
const MAX_FILE_BYTES: u64 = 160_000;
const MIN_BLOCK_LINES: usize = 8;
const MAX_BLOCK_LINES: usize = 60;

pub struct FimPair {
    pub kind: &'static str,
    pub prompt: String,
    pub response: String,
}

fn collect_paths(root: &Path, out: &mut Vec<PathBuf>, cap: usize) {
    if !root.exists() {
        return;
    }
    if root.is_file() {
        if out.len() < cap {
            out.push(root.to_path_buf());
        }
        return;
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(current) = stack.pop() {
        if out.len() >= cap {
            break;
        }
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|item| item.ok().map(|e| e.path()))
            .collect();
        paths.sort();
        for path in paths {
            if out.len() >= cap {
                break;
            }
            if path.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or("");
                if matches!(name, "target" | ".git" | "tests") {
                    continue;
                }
                stack.push(path);
            } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
}

fn function_blocks(source: &str) -> Vec<Vec<String>> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    let mut index = 0_usize;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim_start();
        let starts = trimmed.contains("fn ")
            && line.contains('(')
            && !trimmed.starts_with("//")
            && !trimmed.starts_with('#');
        if !starts {
            index += 1;
            continue;
        }
        let mut depth = 0_i32;
        let mut opened = false;
        let mut block: Vec<String> = Vec::new();
        let mut cursor = index;
        while cursor < lines.len() && block.len() < MAX_BLOCK_LINES {
            let current = lines[cursor];
            block.push(current.to_owned());
            for ch in current.chars() {
                match ch {
                    '{' => {
                        depth += 1;
                        opened = true;
                    }
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            cursor += 1;
            if opened && depth <= 0 {
                break;
            }
        }
        index = cursor.max(index.saturating_add(1));
        if opened
            && depth == 0
            && block.len() >= MIN_BLOCK_LINES
            && block.len() <= MAX_BLOCK_LINES
            && !block.iter().any(|row| row.contains("unsafe"))
        {
            out.push(block);
        }
    }
    out
}

fn fim_pair(block: &[String], ordinal: usize) -> Option<FimPair> {
    let len = block.len();
    if len < 6 {
        return None;
    }
    let cut_len = 3 + (ordinal % 4);
    let region = len.saturating_sub(cut_len).saturating_sub(2);
    if region == 0 {
        return None;
    }
    let cut_start = 1 + (ordinal % region);
    if cut_start.saturating_add(cut_len) >= len {
        return None;
    }
    let mut prompt_lines: Vec<&str> = Vec::new();
    for row in &block[..cut_start] {
        prompt_lines.push(row.as_str());
    }
    prompt_lines.push("<FIM>");
    for row in &block[cut_start + cut_len..] {
        prompt_lines.push(row.as_str());
    }
    let response = block[cut_start..cut_start + cut_len].join("\n");
    if response.trim().is_empty() {
        return None;
    }
    Some(FimPair {
        kind: "fim",
        prompt: prompt_lines.join("\n"),
        response,
    })
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn replace_ident(line: &str, name: &str, replacement: &str) -> (String, bool) {
    let bytes = line.as_bytes();
    let needle = name.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut index = 0_usize;
    let mut changed = false;
    while index < bytes.len() {
        let matched = index + needle.len() <= bytes.len()
            && &bytes[index..index + needle.len()] == needle
            && (index == 0 || !is_ident(bytes[index - 1]))
            && (index + needle.len() == bytes.len() || !is_ident(bytes[index + needle.len()]));
        if matched {
            out.push_str(replacement);
            index += needle.len();
            changed = true;
        } else {
            let ch = line[index..].chars().next().unwrap_or(' ');
            out.push(ch);
            index += ch.len_utf8();
        }
    }
    (out, changed)
}

fn first_param(signature: &str) -> Option<String> {
    let open = signature.find('(')?;
    let rest = signature.get(open + 1..)?;
    let close = rest.find(')')?;
    let inside = rest.get(..close)?;
    let first = inside.split(',').next()?.trim();
    if first.is_empty() || first == "self" || first.starts_with('&') {
        return None;
    }
    let name = first
        .split(':')
        .next()?
        .trim()
        .trim_start_matches("mut ")
        .trim();
    if name.is_empty()
        || !name
            .chars()
            .all(|value| value.is_ascii_alphanumeric() || value == '_')
    {
        return None;
    }
    Some(name.to_owned())
}

fn error_fix_pair(block: &[String], mode: usize) -> Option<FimPair> {
    let original = block.join("\n");
    let mut broken = block.to_vec();
    let error_text = match mode % 3 {
        0 => {
            let position = block
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, line)| {
                    line.trim_start().starts_with("return ") && line.trim_end().ends_with(';')
                })?
                .0;
            "    return \"bpc_e0308_type\";".clone_into(&mut broken[position]);
            "error[E0308]: mismatched types: expected integer, found &str".to_owned()
        }
        1 => {
            let param = first_param(&block[0])?;
            let mut changed = false;
            for line in broken.iter_mut().skip(1) {
                let (next, touched) = replace_ident(line, &param, "0");
                if touched {
                    *line = next;
                    changed = true;
                }
            }
            if !changed {
                return None;
            }
            format!("E0532 parameter `{param}` has no real dataflow in function")
        }
        _ => {
            let position = block
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, line)| line.contains("<="))?
                .0;
            broken[position] = broken[position].replacen("<=", "<", 1);
            "assertion `left == right` failed: off-by-one at boundary".to_owned()
        }
    };
    let prompt = format!("{}\n{}", broken.join("\n"), error_text);
    Some(FimPair {
        kind: "error_fix",
        prompt,
        response: original,
    })
}

pub fn collect_fim_pairs(limit: usize) -> Vec<FimPair> {
    let roots = [
        PathBuf::from("C:/B-Plus/.bpc/corpus_senior/7_hyalite_main"),
        PathBuf::from(
            "C:/B-Plus/.bpc/corpus_senior/2_own_crates/bpc-vault/assets/rust_stdlib_full_map.txt",
        ),
        PathBuf::from("C:/B-Plus/.bpc/corpus_senior/5_rust_std"),
    ];
    let mut files = Vec::new();
    for root in &roots {
        collect_paths(root, &mut files, 1200);
        if files.len() >= 1200 {
            break;
        }
    }
    let mut blocks: Vec<Vec<String>> = Vec::new();
    let block_cap = limit.saturating_mul(2).max(16);
    for path in files {
        if blocks.len() >= block_cap {
            break;
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_FILE_BYTES || meta.len() < 200 {
            continue;
        }
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        for block in function_blocks(&source) {
            blocks.push(block);
            if blocks.len() >= block_cap {
                break;
            }
        }
    }
    let fix_target = limit / 2;
    let fim_target = limit.saturating_sub(fix_target);
    let mut repair_pairs: Vec<FimPair> = Vec::new();
    let mut masked_pairs: Vec<FimPair> = Vec::new();
    for (ordinal, block) in blocks.iter().enumerate() {
        if repair_pairs.len() < fix_target {
            for attempt in 0..3 {
                if let Some(pair) = error_fix_pair(block, ordinal.saturating_add(attempt) % 3) {
                    repair_pairs.push(pair);
                    break;
                }
            }
        }
        if masked_pairs.len() < fim_target
            && let Some(pair) = fim_pair(block, ordinal)
        {
            masked_pairs.push(pair);
        }
        if repair_pairs.len() >= fix_target && masked_pairs.len() >= fim_target {
            break;
        }
    }
    let mut pairs = Vec::with_capacity(repair_pairs.len().saturating_add(masked_pairs.len()));
    let mut fix_iter = repair_pairs.into_iter();
    let mut fim_iter = masked_pairs.into_iter();
    loop {
        let took_masked = fim_iter.next().is_some_and(|pair| {
            pairs.push(pair);
            true
        });
        let took_repair = fix_iter.next().is_some_and(|pair| {
            pairs.push(pair);
            true
        });
        if !took_masked && !took_repair {
            break;
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::{error_fix_pair, fim_pair, function_blocks};

    fn sample_block() -> Vec<String> {
        vec![
            "pub fn clamp_sum(values: &[i64], limit: i64) -> i64 {".to_owned(),
            "    let mut total = 0_i64;".to_owned(),
            "    for value in values {".to_owned(),
            "        if *value <= limit {".to_owned(),
            "            total += *value;".to_owned(),
            "        }".to_owned(),
            "    }".to_owned(),
            "    return total;".to_owned(),
            "}".to_owned(),
        ]
    }

    #[test]
    fn fim_pair_removes_three_to_six_lines_into_response() {
        let block = sample_block();
        let pair = fim_pair(&block, 0).expect("fim pair");
        assert!(pair.prompt.contains("<FIM>"));
        let removed = pair.response.lines().count();
        assert!((3..=6).contains(&removed));
        assert!(!pair.prompt.contains("<FIM>\n    let mut total = 0_i64;"));
    }

    #[test]
    fn error_fix_pair_builds_type_dataflow_and_off_by_one_variants() {
        let block = sample_block();
        let e0308 = error_fix_pair(&block, 0).expect("type error");
        assert!(e0308.prompt.contains("E0308"));
        assert!(e0308.response.contains("return total;"));
        let e0532 = error_fix_pair(&block, 1).expect("dataflow error");
        assert!(e0532.prompt.contains("E0532"));
        assert!(e0532.prompt.contains("`values`"));
        let off = error_fix_pair(&block, 2).expect("off by one");
        assert!(off.prompt.contains("*value < limit"));
        assert!(off.response.contains("<="));
    }

    #[test]
    fn function_blocks_extracts_balanced_functions() {
        let source = "fn a() {\n let x = 1;\n}\n\nfn b(v: i64) -> i64 {\n let y = v + 1;\n let z = y * 2;\n let w = z + y;\n let q = w - z;\n let r = q * 2;\n return r;\n}\n";
        let blocks = function_blocks(source);
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0][0].contains("fn b"));
    }
}
