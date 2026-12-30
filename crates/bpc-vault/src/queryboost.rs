#[derive(Clone, Debug)]
pub struct QuerySignals {
    pub rust: bool,
    pub tokens: Vec<String>,
}

fn raw_tokens(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '/' | '.') {
            current.push(ch);
        } else if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out.into_iter()
        .map(|token| {
            token
                .trim_matches(|ch: char| matches!(ch, '.' | '/' | '-' | '_'))
                .to_owned()
        })
        .filter(|token| token.chars().count() >= 2)
        .take(16)
        .collect()
}

fn is_pascal(token: &str) -> bool {
    let mut chars = token.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_uppercase()
        && token.chars().any(|ch| ch.is_ascii_lowercase())
        && token.chars().all(|ch| ch.is_ascii_alphanumeric())
}

fn is_rust_token(token: &str) -> bool {
    if token.contains('_') && token.chars().any(|ch| ch.is_ascii_alphabetic()) {
        return true;
    }
    if token.contains('-') && token.chars().any(|ch| ch.is_ascii_alphabetic()) {
        return true;
    }
    let extension = std::path::Path::new(token)
        .extension()
        .and_then(|ext| ext.to_str());
    if extension
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rs") || ext.eq_ignore_ascii_case("bplus"))
        || token.contains('/')
        || token.contains("crates/")
    {
        return true;
    }
    is_pascal(token)
}

pub fn signals(raw: &str) -> QuerySignals {
    let tokens = raw_tokens(raw);
    let rust = tokens.iter().any(|token| is_rust_token(token));
    QuerySignals { rust, tokens }
}

pub fn boost(node_id: &str, body: &str, score: f64, signals: &QuerySignals) -> f64 {
    if !signals.rust {
        return score;
    }
    if node_id.starts_with("tree-project-") {
        let lower = body.to_ascii_lowercase();
        let mut exact = 0_usize;
        let mut partial = 0_usize;
        for token in &signals.tokens {
            if body.contains(token.as_str()) {
                exact += 1;
            } else if token.chars().count() >= 4 && lower.contains(&token.to_ascii_lowercase()) {
                partial += 1;
            }
        }
        let exact_f = f64::from(u32::try_from(exact).unwrap_or(u32::MAX));
        let partial_f = f64::from(u32::try_from(partial).unwrap_or(u32::MAX));
        return score.mul_add(5.0, exact_f.mul_add(30.0, partial_f * 6.0));
    }
    if node_id.starts_with("pipeline-") {
        return score * 4.0;
    }
    if node_id.starts_with("src-") {
        return score * 0.12;
    }
    score
}
