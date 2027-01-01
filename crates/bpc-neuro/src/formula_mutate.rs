const ATOMIC_TOKENS: [&str; 18] = [
    "0", "1", "2", "4", "8", "16", "32", "63", "64", "true", "false", "+", "-", "*", "&", "|", "^",
    "<<",
];

fn mix(seed: u32, index: usize) -> u32 {
    let mut value = seed
        .wrapping_add(
            u32::try_from(index)
                .unwrap_or(u32::MAX)
                .wrapping_mul(2_654_435_761),
        )
        .wrapping_add(0x9E37_79B9);
    value ^= value >> 16;
    value = value.wrapping_mul(0x85EB_CA6B);
    value ^= value >> 13;
    value = value.wrapping_mul(0xC2B2_AE35);
    value ^ (value >> 16)
}

fn strip_suffixes(source: &str) -> String {
    source
        .replace(" + 0", "")
        .replace(" - 0", "")
        .replace(" * 1", "")
        .replace(" == true", "")
        .replace(" != false", "")
}

fn apply_rules(source: &str, choice: u32) -> String {
    let (optimized, _) = crate::neuro_agent_opt::optimize_source(source);
    let out = if choice & 1 == 0 {
        optimized
    } else {
        source.to_owned()
    };
    if choice & 2 != 0 {
        strip_suffixes(&out)
    } else {
        out
    }
}

fn replace_span(source: &str, start: usize, end: usize, replacement: &str) -> Option<String> {
    let mut out = String::with_capacity(source.len().saturating_add(replacement.len()));
    out.push_str(source.get(..start)?);
    out.push_str(replacement);
    out.push_str(source.get(end..)?);
    Some(out)
}

fn token_spans(source: &str) -> Vec<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = bytes.get(index).copied().unwrap_or(0);
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            let start = index;
            while index < bytes.len() {
                let next = bytes.get(index).copied().unwrap_or(0);
                if !(next.is_ascii_alphanumeric() || next == b'_') {
                    break;
                }
                index += 1;
            }
            spans.push((start, index));
            continue;
        }
        if matches!(byte, b'+' | b'-' | b'*' | b'<' | b'>' | b'&' | b'|' | b'^') {
            spans.push((index, index.saturating_add(1)));
        }
        index += 1;
    }
    spans
}

fn token_mutation(source: &str, seed: u32) -> String {
    let spans = token_spans(source);
    if spans.is_empty() {
        return source.to_owned();
    }
    let pick = usize::try_from(seed).unwrap_or(0) % spans.len();
    let Some(&(start, end)) = spans.get(pick) else {
        return source.to_owned();
    };
    let replacement = ATOMIC_TOKENS
        .get(usize::try_from(seed >> 8).unwrap_or(0) % ATOMIC_TOKENS.len())
        .copied()
        .unwrap_or("0");
    replace_span(source, start, end, replacement).unwrap_or_else(|| source.to_owned())
}

pub fn generate_variants(baseline: &str, count: usize, seed: u32) -> Vec<String> {
    let (optimized, _) = crate::neuro_agent_opt::optimize_source(baseline);
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let mixed = mix(seed, index);
        let candidate = if index == 0 {
            optimized.clone()
        } else if index < count / 4 {
            apply_rules(baseline, mixed >> 8)
        } else if index < count / 2 {
            token_mutation(&optimized, mixed)
        } else if index < (count * 3) / 4 {
            strip_suffixes(&apply_rules(baseline, mixed >> 8))
        } else {
            token_mutation(&apply_rules(baseline, mixed >> 8), mixed.rotate_left(7))
        };
        out.push(candidate);
    }
    out
}
