use crate::neuro_agent_plan_intent::has_any;

fn parse_signed_at(bytes: &[u8], start: usize) -> Option<i64> {
    let mut index = start;
    while bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_whitespace())
    {
        index = index.saturating_add(1);
    }
    let mut sign = 1_i64;
    match bytes.get(index) {
        Some(b'-') => {
            sign = -1;
            index = index.saturating_add(1);
        }
        Some(b'+') => index = index.saturating_add(1),
        _ => {}
    }
    let begin = index;
    while bytes.get(index).is_some_and(|byte| byte.is_ascii_digit()) {
        index = index.saturating_add(1);
    }
    if index == begin {
        return None;
    }
    let text = std::str::from_utf8(bytes.get(begin..index)?).ok()?;
    text.parse::<i64>()
        .ok()
        .map(|value| value.saturating_mul(sign))
}

fn marker_hits(lower: &str, bytes: &[u8]) -> Vec<(usize, usize, i64)> {
    let markers = [
        "return",
        "returns",
        "верни",
        "вернуть",
        "->",
        "=>",
        "otherwise",
        "else",
        "иначе",
        "в противном случае",
    ];
    let mut hits = Vec::new();
    for marker in markers {
        let mut from = 0_usize;
        while let Some(relative) = lower.get(from..).and_then(|tail| tail.find(marker)) {
            let position = from.saturating_add(relative);
            let after = position.saturating_add(marker.len());
            if let Some(value) = parse_signed_at(bytes, after)
                && !hits.iter().any(|(seen, _, _)| *seen == position)
            {
                hits.push((position, 0_usize, value));
            }
            from = after.max(position.saturating_add(1));
        }
    }
    hits
}

fn leading_label_hits(lower: &str, bytes: &[u8]) -> Vec<(usize, usize, i64)> {
    let mut hits = Vec::new();
    let mut start = 0_usize;
    for (index, byte) in lower
        .bytes()
        .enumerate()
        .chain(std::iter::once((lower.len(), b'\n')))
    {
        if !matches!(byte, b',' | b';' | b'\n') {
            continue;
        }
        let Some(segment) = lower.get(start..index) else {
            start = index.saturating_add(1);
            continue;
        };
        let trimmed = segment.trim_start();
        let offset = segment.len().saturating_sub(trimmed.len());
        let position = start.saturating_add(offset);
        if let Some(value) = parse_signed_at(bytes, position) {
            let has_condition = has_any(
                segment,
                &[
                    " if ",
                    " when ",
                    " если ",
                    "->",
                    "=>",
                    " otherwise",
                    " else",
                    " иначе",
                ],
            );
            if has_condition && !hits.iter().any(|(seen, _, _)| *seen == position) {
                hits.push((position, 1_usize, value));
            }
        }
        start = index.saturating_add(1);
    }
    hits
}

fn label_values(text: &str) -> Vec<i64> {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    let mut hits = marker_hits(&lower, bytes);
    hits.extend(leading_label_hits(&lower, bytes));
    hits.sort_by_key(|(position, order, _)| (*position, *order));
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for (position, _, value) in hits {
        if seen.contains(&position) {
            continue;
        }
        seen.push(position);
        out.push(value);
    }
    out
}

pub fn classify_labels(text: &str, lower: &str) -> Vec<i64> {
    let explicit = label_values(text);
    if explicit.len() >= 2 {
        return explicit.into_iter().take(6).collect();
    }
    let has_zero = has_any(lower, &["zero", "== 0", "ноль", "нул", "равно 0"]);
    let has_threshold = has_any(
        lower,
        &["less", "below", "threshold", "меньше", "порог", "лимит"],
    );
    if has_zero && has_threshold {
        vec![-1, 0, 1, 2]
    } else if has_zero {
        vec![-1, 0, 1]
    } else if has_threshold {
        vec![0, 1]
    } else {
        vec![-1, 1]
    }
}
