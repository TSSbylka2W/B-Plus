use crate::model::Node;
use std::collections::BTreeSet;

const CYRILLIC_SUFFIXES: [&str; 31] = [
    "ами", "ями", "ого", "ему", "ыми", "ими", "ая", "яя", "ое", "ее", "ой", "ей", "ов", "ев", "ам",
    "ям", "ом", "ем", "ах", "ях", "ий", "ый", "ую", "юю", "а", "я", "о", "е", "ы", "и", "ь",
];

const STOPWORDS: [&str; 83] = [
    "the",
    "and",
    "for",
    "with",
    "that",
    "this",
    "from",
    "into",
    "onto",
    "are",
    "was",
    "were",
    "not",
    "but",
    "has",
    "have",
    "had",
    "can",
    "will",
    "would",
    "should",
    "could",
    "of",
    "to",
    "in",
    "on",
    "or",
    "an",
    "is",
    "be",
    "as",
    "by",
    "at",
    "it",
    "its",
    "все",
    "для",
    "что",
    "как",
    "это",
    "или",
    "при",
    "над",
    "под",
    "без",
    "если",
    "на",
    "по",
    "из",
    "от",
    "до",
    "за",
    "не",
    "add",
    "new",
    "fix",
    "make",
    "create",
    "update",
    "implement",
    "change",
    "improve",
    "find",
    "show",
    "get",
    "set",
    "run",
    "write",
    "read",
    "use",
    "using",
    "need",
    "want",
    "please",
    "help",
    "crate",
    "code",
    "file",
    "rule",
    "symbol",
    "context",
    "target",
    "function",
];

pub fn occurrences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split(|ch: char| !ch.is_alphanumeric()) {
        if raw.len() < 2 || raw.chars().count() < 2 {
            continue;
        }
        if raw.is_ascii() {
            if raw.bytes().any(|byte| byte.is_ascii_uppercase()) {
                out.push(raw.to_ascii_lowercase());
            } else {
                out.push(raw.to_owned());
            }
        } else if raw.chars().any(char::is_uppercase) {
            out.push(raw.to_lowercase());
        } else {
            out.push(raw.to_owned());
        }
    }
    out
}

pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = occurrences(text);
    out.sort();
    out.dedup();
    out
}

pub fn is_stopword(token: &str) -> bool {
    STOPWORDS.contains(&token)
}

fn stem_ascii(token: &str) -> String {
    let mut word = token.to_owned();
    if word.ends_with("ies") && word.len() > 4 {
        word.truncate(word.len() - 3);
        word.push('y');
        return word;
    }
    if word.ends_with("sses")
        || word.ends_with("ches")
        || word.ends_with("shes")
        || word.ends_with("xes")
        || word.ends_with("zes")
    {
        word.truncate(word.len() - 2);
        return word;
    }
    if word.ends_with('s') && !word.ends_with("ss") && word.len() > 3 {
        word.truncate(word.len() - 1);
        return word;
    }
    for suffix in ["ization", "izer", "ize"] {
        if word.ends_with(suffix) && word.len() > suffix.len() + 4 {
            word.truncate(word.len() - suffix.len());
            return word;
        }
    }
    for suffix in ["ing", "ed"] {
        if word.ends_with(suffix) && word.len() > suffix.len() + 3 {
            word.truncate(word.len() - suffix.len());
            return word;
        }
    }
    if word.ends_with("ly") && word.len() > 5 {
        word.truncate(word.len() - 2);
    }
    word
}

fn stem_cyrillic(token: &str) -> String {
    for suffix in CYRILLIC_SUFFIXES {
        if let Some(prefix) = token.strip_suffix(suffix)
            && prefix.chars().count() >= 3
        {
            return prefix.to_owned();
        }
    }
    token.to_owned()
}

pub fn stem(token: &str) -> String {
    if token.is_ascii() {
        stem_ascii(token)
    } else {
        stem_cyrillic(token)
    }
}

pub fn clip_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let mut out: String = text.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

pub fn combined_text(id: &str, title: &str, tags: &str, body: &str) -> String {
    let mut text = String::with_capacity(id.len() + title.len() + tags.len() + body.len() + 3);
    text.push_str(id);
    text.push(' ');
    text.push_str(title);
    text.push(' ');
    text.push_str(tags);
    text.push(' ');
    text.push_str(body);
    text
}

pub fn node_tokens(node: &Node) -> Vec<String> {
    let tags = node.tags.join(" ");
    let text = combined_text(&node.id, &node.title, &tags, &node.body);
    let mut out = BTreeSet::new();
    for token in tokenize(&text) {
        let stemmed = stem(&token);
        out.insert(token);
        if stemmed.chars().count() >= 2 {
            out.insert(stemmed);
        }
    }
    out.into_iter().collect()
}

pub fn extract_links(body: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else {
            break;
        };
        let target = after[..end].trim();
        if !target.is_empty() {
            links.push(target.to_owned());
        }
        rest = &after[end + 2..];
    }
    links.sort();
    links.dedup();
    links
}

#[cfg(test)]
mod tests {
    use super::{occurrences, stem, tokenize};

    #[test]
    fn tokenizes_and_stems_english_and_russian() {
        let tokens = tokenize("Addresses E0415 ошибка потоки");
        assert!(tokens.iter().any(|token| token == "addresses"));
        assert!(tokens.iter().any(|token| token == "e0415"));
        assert!(tokens.iter().any(|token| token == "ошибка"));
        assert_eq!(stem("addresses"), "address");
        assert_eq!(stem("threads"), "thread");
        assert_eq!(stem("ошибка"), "ошибк");
        assert_eq!(stem("потоков"), "поток");
        assert_eq!(occurrences("a bb cc").len(), 2);
    }
}
