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

pub fn marker_numbers(text: &str, markers: &[&str]) -> Vec<i64> {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    let mut hits: Vec<(usize, i64)> = Vec::new();
    for marker in markers {
        let mut from = 0_usize;
        while let Some(relative) = lower.get(from..).and_then(|tail| tail.find(marker)) {
            let position = from.saturating_add(relative);
            let after = position.saturating_add(marker.len());
            if let Some(value) = parse_signed_at(bytes, after)
                && !hits.iter().any(|(seen, _)| *seen == position)
            {
                hits.push((position, value));
            }
            from = after.max(position.saturating_add(1));
        }
    }
    hits.sort_by_key(|(position, _)| *position);
    hits.into_iter().map(|(_, value)| value).collect()
}

fn all_numbers(text: &str) -> Vec<i64> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_digit()
            || ((byte == b'-' || byte == b'+')
                && bytes
                    .get(index.saturating_add(1))
                    .is_some_and(u8::is_ascii_digit))
        {
            let boundary = index == 0
                || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_');
            if boundary && let Some(value) = parse_signed_at(bytes, index) {
                out.push(value);
            }
            while bytes
                .get(index)
                .is_some_and(|value| value.is_ascii_digit() || *value == b'-' || *value == b'+')
            {
                index = index.saturating_add(1);
            }
            continue;
        }
        index = index.saturating_add(1);
    }
    out
}

fn first_number(text: &str, groups: &[&[&str]]) -> Option<i64> {
    for markers in groups {
        let values = marker_numbers(text, markers);
        if let Some(value) = values.iter().copied().find(|value| *value != 0) {
            return Some(value);
        }
        if let Some(value) = values.first().copied() {
            return Some(value);
        }
    }
    None
}

pub fn find_threshold(text: &str) -> Option<i64> {
    first_number(
        text,
        &[
            &["threshold", "порог", "limit", "лимит"],
            &[
                "less than",
                "below",
                "under",
                "smaller than",
                "меньше",
                "ниже",
            ],
            &["<", ">"],
        ],
    )
}

pub fn find_range(text: &str) -> Option<(i64, i64)> {
    let numbers = all_numbers(text);
    match numbers.as_slice() {
        [] => None,
        [single] => {
            let span = single.abs().max(1);
            Some((-span, span))
        }
        [first, second, ..] => Some((*first.min(second), *first.max(second))),
    }
}
