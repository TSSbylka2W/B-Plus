use crate::tokenizer::Tokenizer;
use crate::{u32_to_usize, usize_to_u32};
use bpc_vault::Vault;

const FORBIDDEN_NEXT_SPECIALS: [&str; 3] = ["<pad>", "<bos>", "<ctx>"];
const DECLARATION_TOKENS: [&str; 13] = [
    "fn", "let", "var", "const", "struct", "enum", "trait", "impl", "type", "import", "export",
    "pub", "priv",
];
const BINARY_OPS: [&str; 18] = [
    "+", "-", "*", "/", "%", "==", "!=", "<", ">", "<=", ">=", "&&", "||", "&", "|", "^", "<<",
    ">>",
];
const CHAIN_OPS: [&str; 17] = [
    "+", "*", "/", "%", "==", "!=", "<", ">", "<=", ">=", "&&", "||", "&", "|", "^", "<<", ">>",
];
const CLOSER_TOKENS: [&str; 5] = [")", "]", "}", ",", ";"];
const VECTOR_OPS: [&str; 13] = [
    "+", "-", "*", "/", "%", "&", "|", "^", "~", "==", "!=", "<<", ">>",
];
const DEFAULT_INT_VECTOR_OPS: [&str; 7] = ["+", "-", "&", "|", "^", "~", "=="];
const DEFAULT_FLOAT_VECTOR_OPS: [&str; 6] = ["+", "-", "*", "/", "==", "!="];

#[derive(Clone, Debug)]
pub struct TransitionMask {
    vocab: usize,
    words_per_row: usize,
    bits: Vec<u64>,
    pub forbidden_pairs: usize,
    pub vault_rules: usize,
}

impl TransitionMask {
    pub fn allow_all(vocab: usize) -> Self {
        let words_per_row = vocab.div_ceil(64);
        Self {
            vocab,
            words_per_row,
            bits: vec![u64::MAX; vocab.saturating_mul(words_per_row)],
            forbidden_pairs: 0,
            vault_rules: 0,
        }
    }

    pub fn vocab(&self) -> usize {
        self.vocab
    }

    fn position(&self, from: u32, to: u32) -> Option<(usize, usize)> {
        let from_index = u32_to_usize(from);
        let to_index = u32_to_usize(to);
        if from_index >= self.vocab || to_index >= self.vocab {
            return None;
        }
        let base = from_index.checked_mul(self.words_per_row)?;
        Some((base.checked_add(to_index / 64)?, to_index % 64))
    }

    pub fn is_allowed(&self, from: u32, to: u32) -> bool {
        let Some((word_index, bit)) = self.position(from, to) else {
            return false;
        };
        self.bits
            .get(word_index)
            .is_some_and(|word| word & (1_u64 << bit) != 0)
    }

    pub fn forbid(&mut self, from: u32, to: u32) {
        let Some((word_index, bit)) = self.position(from, to) else {
            return;
        };
        let Some(word) = self.bits.get_mut(word_index) else {
            return;
        };
        let flag = 1_u64 << bit;
        if *word & flag != 0 {
            *word &= !flag;
            self.forbidden_pairs = self.forbidden_pairs.saturating_add(1);
        }
    }

    pub fn allow(&mut self, from: u32, to: u32) {
        let Some((word_index, bit)) = self.position(from, to) else {
            return;
        };
        let Some(word) = self.bits.get_mut(word_index) else {
            return;
        };
        let flag = 1_u64 << bit;
        if *word & flag == 0 {
            *word |= flag;
            self.forbidden_pairs = self.forbidden_pairs.saturating_sub(1);
        }
    }

    pub fn from_vault(vault: &Vault, tokenizer: &Tokenizer) -> Self {
        let mut mask = Self::allow_all(tokenizer.len());
        mask.apply_special_rules(tokenizer);
        mask.apply_grammar_rules(tokenizer);
        mask.apply_vault_rules(vault, tokenizer);
        mask
    }

    fn forbid_all(&mut self, froms: &[u32], tos: &[u32]) {
        for &from in froms {
            for &to in tos {
                self.forbid(from, to);
            }
        }
    }

    fn collect_ids(tokenizer: &Tokenizer, pieces: &[&str]) -> Vec<u32> {
        pieces
            .iter()
            .filter_map(|piece| tokenizer.token_id(piece))
            .collect()
    }

    fn apply_special_rules(&mut self, tokenizer: &Tokenizer) {
        let specials = Self::collect_ids(tokenizer, &FORBIDDEN_NEXT_SPECIALS);
        for from_index in 0..self.vocab {
            let from = usize_to_u32(from_index);
            for &to in &specials {
                self.forbid(from, to);
            }
        }
    }

    fn apply_grammar_rules(&mut self, tokenizer: &Tokenizer) {
        let declarations = Self::collect_ids(tokenizer, &DECLARATION_TOKENS);
        let binary = Self::collect_ids(tokenizer, &BINARY_OPS);
        let chain = Self::collect_ids(tokenizer, &CHAIN_OPS);
        let closers = Self::collect_ids(tokenizer, &CLOSER_TOKENS);
        let mut after_declaration = binary.clone();
        after_declaration.extend_from_slice(&closers);
        self.forbid_all(&declarations, &after_declaration);
        let mut after_operator = chain;
        after_operator.extend_from_slice(&closers);
        self.forbid_all(&binary, &after_operator);
    }

    fn vector_is_float(piece: &str) -> Option<bool> {
        let (base, lanes) = piece.split_once('x')?;
        if lanes.is_empty() || !lanes.chars().all(|ch| ch.is_ascii_digit()) {
            return None;
        }
        let known = matches!(
            base,
            "u8" | "i8" | "u16" | "i16" | "u32" | "i32" | "u64" | "i64" | "f32" | "f64"
        );
        known.then_some(base.starts_with('f'))
    }

    fn extract_ops(body: &str, marker: &str) -> Vec<String> {
        for line in body.lines() {
            let Some(at) = line.find(marker) else {
                continue;
            };
            let rest = line.get(at.saturating_add(marker.len())..).unwrap_or("");
            let Some(open) = rest.find('`') else {
                continue;
            };
            let tail = rest.get(open.saturating_add(1)..).unwrap_or("");
            let Some(close) = tail.find('`') else {
                continue;
            };
            let ops = tail.get(..close).unwrap_or("");
            return ops.split_whitespace().map(str::to_owned).collect();
        }
        Vec::new()
    }

    fn apply_vector_rule(
        &mut self,
        tokenizer: &Tokenizer,
        token_id: u32,
        allowed: &[String],
        vector_ops: &[u32],
    ) {
        for (index, piece) in VECTOR_OPS.iter().enumerate() {
            let Some(&op_id) = vector_ops.get(index) else {
                continue;
            };
            let allowed_op = allowed.iter().any(|item| item == piece);
            if !allowed_op && tokenizer.token_id(piece) == Some(op_id) {
                self.forbid(token_id, op_id);
            }
        }
    }

    fn apply_vault_rules(&mut self, vault: &Vault, tokenizer: &Tokenizer) {
        let ops_node = vault.nodes.iter().find(|node| {
            node.id == "rules-ops-matrix" || node.tags.iter().any(|tag| tag == "operators")
        });
        let mut int_ops: Vec<String> = DEFAULT_INT_VECTOR_OPS
            .iter()
            .map(|item| (*item).to_owned())
            .collect();
        let mut float_ops: Vec<String> = DEFAULT_FLOAT_VECTOR_OPS
            .iter()
            .map(|item| (*item).to_owned())
            .collect();
        if let Some(node) = ops_node {
            self.vault_rules = self.vault_rules.saturating_add(1);
            let parsed_int = Self::extract_ops(&node.body, "integer vectors");
            if !parsed_int.is_empty() {
                int_ops = parsed_int;
            }
            let parsed_float = Self::extract_ops(&node.body, "float vectors");
            if !parsed_float.is_empty() {
                float_ops = parsed_float;
            }
        }
        let vector_ops: Vec<u32> = VECTOR_OPS
            .iter()
            .map(|piece| tokenizer.token_id(piece).unwrap_or(u32::MAX))
            .collect();
        for index in 0..tokenizer.len() {
            let token_id = usize_to_u32(index);
            let Some(piece) = tokenizer.token_str(token_id) else {
                continue;
            };
            let Some(is_float) = Self::vector_is_float(piece) else {
                continue;
            };
            let allowed = if is_float { &float_ops } else { &int_ops };
            self.apply_vector_rule(tokenizer, token_id, allowed, &vector_ops);
        }
    }

    pub fn mask_logits(&self, prev: Option<u32>, logits: &[i16]) -> Vec<i16> {
        let Some(from) = prev else {
            return logits.to_vec();
        };
        logits
            .iter()
            .enumerate()
            .map(|(index, &score)| {
                let to = usize_to_u32(index);
                if self.is_allowed(from, to) {
                    score
                } else {
                    i16::MIN
                }
            })
            .collect()
    }

    pub fn best_next(&self, prev: Option<u32>, logits: &[i16]) -> Option<u32> {
        let mut best: Option<(i16, u32)> = None;
        for (index, &score) in logits.iter().take(self.vocab).enumerate() {
            let to = usize_to_u32(index);
            if let Some(from) = prev
                && !self.is_allowed(from, to)
            {
                continue;
            }
            if best.is_none_or(|(best_score, _)| score > best_score) {
                best = Some((score, to));
            }
        }
        best.map(|(_, token)| token)
    }
}
