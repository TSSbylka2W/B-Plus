use crate::code_tokenizer::CodeTokenizer;

const EXTRA_SUFFIXES: [&str; 22] = [
    "ованиями",
    "ованием",
    "ования",
    "ование",
    "овать",
    "ать",
    "ять",
    "ить",
    "еть",
    "уть",
    "ого",
    "его",
    "ами",
    "ями",
    "ой",
    "ей",
    "ый",
    "ий",
    "ая",
    "яя",
    "ые",
    "ие",
];

fn word_end(data: &[u8], start: usize) -> usize {
    if data.get(start).is_none() {
        return start;
    }
    let mut end = start;
    while let Some(&byte) = data.get(end) {
        if byte >= 0x80 || byte.is_ascii_alphabetic() {
            end = end.saturating_add(1);
        } else {
            break;
        }
    }
    if end == start {
        start.saturating_add(1)
    } else {
        end
    }
}

fn lookup_variants(tokenizer: &CodeTokenizer, word: &str) -> Option<u32> {
    let lower = word.to_lowercase();
    if let Some(id) = tokenizer.token_id(&lower) {
        return Some(id);
    }
    let stemmed = bpc_vault::stem(&lower);
    if let Some(id) = tokenizer.token_id(&stemmed) {
        return Some(id);
    }
    for suffix in EXTRA_SUFFIXES {
        if let Some(prefix) = lower.strip_suffix(suffix)
            && prefix.chars().count() >= 3
            && let Some(id) = tokenizer.token_id(prefix)
        {
            return Some(id);
        }
    }
    None
}

pub fn normalized_token(
    tokenizer: &CodeTokenizer,
    data: &[u8],
    start: usize,
) -> Option<(u32, usize)> {
    let end = word_end(data, start);
    if end <= start {
        return None;
    }
    let word = std::str::from_utf8(data.get(start..end)?).ok()?;
    if word.chars().count() < 3 {
        return None;
    }
    let id = lookup_variants(tokenizer, word)?;
    Some((id, end.saturating_sub(start)))
}
