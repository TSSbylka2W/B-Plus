use crate::bpe_encode::BpeTokenizer;
use std::collections::HashMap;

fn byte_chars() -> Vec<char> {
    let mut table = Vec::with_capacity(256);
    let mut next = 256_u32;
    for byte in 0_u16..=255 {
        let direct = (33..=126).contains(&byte)
            || (161..=172).contains(&byte)
            || (174..=255).contains(&byte);
        let code = if direct {
            u32::from(byte)
        } else {
            let assigned = next;
            next += 1;
            assigned
        };
        table.push(char::from_u32(code).unwrap_or('\0'));
    }
    table
}

type TestTables = (
    BpeTokenizer,
    HashMap<String, u32>,
    HashMap<(String, String), usize>,
    Vec<char>,
);

fn reference_encode(
    ids: &HashMap<String, u32>,
    ranks: &HashMap<(String, String), usize>,
    byte_chars: &[char],
    text: &str,
    out: &mut Vec<u32>,
) {
    let mut pieces: Vec<String> = text
        .as_bytes()
        .iter()
        .map(|byte| byte_chars[usize::from(*byte)].to_string())
        .collect();
    while pieces.len() >= 2 {
        let mut best: Option<(usize, usize)> = None;
        for index in 0..pieces.len() - 1 {
            let pair = (pieces[index].clone(), pieces[index + 1].clone());
            if let Some(rank) = ranks.get(&pair)
                && best.is_none_or(|(_, best_rank)| *rank < best_rank)
            {
                best = Some((index, *rank));
            }
        }
        let Some((index, _)) = best else {
            break;
        };
        let left = pieces[index].clone();
        let right = pieces[index + 1].clone();
        pieces.splice(index..=index + 1, [format!("{left}{right}")]);
        while let Some(position) = pieces
            .windows(2)
            .position(|window| window[0] == left && window[1] == right)
        {
            pieces.splice(position..=position + 1, [format!("{left}{right}")]);
        }
    }
    for piece in pieces {
        if let Some(id) = ids.get(&piece) {
            out.push(*id);
        }
    }
}

fn sample_tokenizer() -> TestTables {
    let chars = byte_chars();
    let merges_raw = [
        ("a", "b"),
        ("d", "e"),
        ("ab", "c"),
        ("de", "f"),
        ("c", "d"),
        (" ", "a"),
        ("b", "c"),
        ("e", "f"),
        ("d", "a"),
        (" ", "d"),
    ];
    let mut vocab: Vec<String> = chars.iter().map(char::to_string).collect();
    vocab.push("<|end|>".to_owned());
    let mut ranks: HashMap<(String, String), usize> = HashMap::new();
    let mut merges: Vec<String> = Vec::new();
    for (rank, (first, second)) in merges_raw.iter().enumerate() {
        ranks.insert(((*first).to_owned(), (*second).to_owned()), rank);
        merges.push(format!("{first} {second}"));
        let joined = format!("{first}{second}");
        if !vocab.contains(&joined) {
            vocab.push(joined);
        }
    }
    let ids: HashMap<String, u32> = vocab
        .iter()
        .enumerate()
        .filter_map(|(index, token)| u32::try_from(index).ok().map(|id| (token.clone(), id)))
        .collect();
    let tokenizer = BpeTokenizer::new(vocab, &merges);
    (tokenizer, ids, ranks, chars)
}

#[test]
fn fast_encoder_matches_reference() {
    let (tokenizer, ids, ranks, chars) = sample_tokenizer();
    let texts = [
        "abcdef dab",
        "abcbcdef dacd",
        " ade  abc   def  ",
        "aaaa bbbb dddd",
        "<|end|>abc def<|end|>",
        "",
    ];
    let special = ids.get("<|end|>").copied().unwrap_or(0);
    for text in texts {
        let mut expected = Vec::new();
        for (index, segment) in text.split("<|end|>").enumerate() {
            if index > 0 {
                expected.push(special);
            }
            reference_encode(&ids, &ranks, &chars, segment, &mut expected);
        }
        assert_eq!(tokenizer.encode(text), expected, "text `{text}`");
    }
}
