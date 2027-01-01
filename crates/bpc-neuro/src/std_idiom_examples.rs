use crate::brain_distill::{DistillExample, encode_example};
use crate::code_tokenizer::CodeTokenizer;

#[path = "std_idiom_atomics.rs"]
mod atomics;
#[path = "std_idiom_collections.rs"]
mod collections;
#[path = "std_idiom_combinators.rs"]
mod combinators;
#[path = "std_idiom_numbers.rs"]
mod numbers;
#[path = "std_idiom_text.rs"]
mod text;

pub const STD_IDIOM_TARGET: usize = 360;

pub(super) fn push(out: &mut Vec<(String, String)>, sig: &str, task: &str, code: String) {
    out.push((format!("{sig} {task}"), code));
}

pub fn idiom_pairs() -> Vec<(String, String)> {
    let mut out = Vec::new();
    collections::add_slices(&mut out);
    collections::add_iterators(&mut out);
    combinators::add_options(&mut out);
    combinators::add_results(&mut out);
    atomics::add_atomics(&mut out);
    text::add_strings(&mut out);
    numbers::add_numbers(&mut out);
    out
}

pub fn examples(limit: usize) -> Vec<DistillExample> {
    let tokenizer = CodeTokenizer::seeded();
    let mut out = Vec::new();
    for (prompt_body, code) in idiom_pairs() {
        if out.len() >= limit {
            break;
        }
        let prompt = format!("{prompt_body}  ");
        if let Some(example) = encode_example(&tokenizer, &prompt, &code) {
            out.push(example);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{STD_IDIOM_TARGET, examples, idiom_pairs};

    #[test]
    fn generates_more_than_three_hundred_std_idiom_pairs() {
        let pairs = idiom_pairs();
        assert!(pairs.len() >= STD_IDIOM_TARGET, "{}", pairs.len());
        let joined = pairs
            .iter()
            .map(|(prompt, code)| format!("{prompt}\n{code}"))
            .collect::<Vec<String>>()
            .join("\n");
        for token in [
            "windows",
            "chunks",
            "binary_search",
            "checked_add",
            "saturating_add",
            "wrapping_mul",
            "fetch_add",
            "and_then",
            "ok_or",
            "map_or",
        ] {
            assert!(joined.contains(token), "missing token {token}");
        }
        let encoded = examples(360);
        assert!(encoded.len() >= 300, "{}", encoded.len());
    }
}
