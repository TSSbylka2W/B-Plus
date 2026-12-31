use crate::ask_bridge::prepare;
use crate::brain_ask::{AskResult, GeneratedToken};
use crate::brain_ask_ops::{
    BLEND, CONTEXT_WEIGHT, LAYER_BLEND, MAX_CONTEXT_BYTES, MAX_CONTEXT_TOKENS, MAX_PROMPT_TOKENS,
    add_embedding, blend_scores, build_lookup, chatml_prompt_with_system, score_rows, token_text,
    tokenize, top_entries,
};
use crate::brain_header::{BrainHeader, BrainEntry};
use crate::brain_payload::decode_matrix_payload;
use crate::dispatch::{backend_label, plan};
use crate::speech_policy::SpeechPolicy;
use crate::truth_audit::AnswerProvenance;
use crate::transplant::TransplantedMatrix;
use crate::vocab_tokens::TokenCodec;
use crate::{NeuroError, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub struct LegacyModel {
    vocab: Vec<String>,
    codec: TokenCodec,
    lookup: Vec<Vec<(Vec<u8>, u32)>>,
    embedding: TransplantedMatrix,
    output: TransplantedMatrix,
    cols: usize,
    im_end_id: Option<u32>,
    end_of_text_id: Option<u32>,
}

fn load_matrix(
    file: &mut File,
    header: &BrainHeader,
    name: &str,
) -> Result<TransplantedMatrix> {
    let entry: &BrainEntry = header
        .entries
        .iter()
        .find(|entry| entry.name == name)
        .ok_or_else(|| NeuroError::Format(format!("brain is missing tensor {name}")))?;
    let length = usize::try_from(entry.data_len)
        .map_err(|_| NeuroError::Format("brain payload too large".to_owned()))?;
    let mut bytes = vec![0_u8; length];
    file.seek(SeekFrom::Start(entry.data_offset))
        .map_err(|error| NeuroError::Io(error.to_string()))?;
    file.read_exact(&mut bytes)
        .map_err(|error| NeuroError::Io(error.to_string()))?;
    decode_matrix_payload(entry, &bytes)
}

fn find_token_id(vocab: &[String], token: &str) -> Option<u32> {
    vocab
        .iter()
        .position(|item| item == token)
        .and_then(|index| u32::try_from(index).ok())
}

pub fn legacy_select_best(scored: &[(f32, u32)], used: &[u32]) -> Option<(f32, u32)> {
    let fresh = scored
        .iter()
        .filter(|(_, id)| !used.contains(id))
        .max_by(|left, right| {
            left.0
                .total_cmp(&right.0)
                .then_with(|| right.1.cmp(&left.1))
        })
        .copied();
    fresh.or_else(|| {
        scored
            .iter()
            .max_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then_with(|| right.1.cmp(&left.1))
            })
            .copied()
    })
}

fn penalize_scored(
    policy: &SpeechPolicy,
    vocab: &[String],
    codec: &TokenCodec,
    scored: &mut [(f32, u32)],
    reply: &str,
) {
    for (score, id) in scored.iter_mut() {
        let text = token_text(vocab, *id, codec);
        *score -= policy.penalty_for(reply, *id, &text);
    }
}

impl LegacyModel {
    pub fn load(file: &mut File, header: &BrainHeader, vocab: Vec<String>) -> Result<Self> {
        let embedding = load_matrix(file, header, "token_embd.weight")?;
        let output = load_matrix(file, header, "output.weight")?;
        if embedding.rows != vocab.len() || output.rows != vocab.len() {
            return Err(NeuroError::Format(
                "brain vocab does not match embedding rows".to_owned(),
            ));
        }
        if embedding.cols != output.cols {
            return Err(NeuroError::Format(
                "brain embedding and output widths differ".to_owned(),
            ));
        }
        let codec = TokenCodec::new();
        let lookup = build_lookup(&vocab, &codec);
        let cols = embedding.cols;
        let im_end_id = find_token_id(&vocab, "<|im_end|>");
        let end_of_text_id = find_token_id(&vocab, "<|endoftext|>");
        Ok(Self {
            vocab,
            codec,
            lookup,
            embedding,
            output,
            cols,
            im_end_id,
            end_of_text_id,
        })
    }

    pub fn vocab_len(&self) -> usize {
        self.vocab.len()
    }

    fn is_stop(&self, id: u32) -> bool {
        Some(id) == self.im_end_id || Some(id) == self.end_of_text_id
    }

    fn logits(&self, hidden: &[f32], used: &[u32], lanes: usize) -> Vec<(f32, u32)> {
        let rows = self.vocab.len();
        let main = score_rows(&self.output.matrix, hidden, rows, used, lanes);
        let residual = score_rows(&self.embedding.matrix, hidden, rows, used, lanes);
        blend_scores(&main, &residual, LAYER_BLEND)
    }

    fn build_hidden(&self, prompt_tokens: &[u32], context_tokens: &[u32]) -> Result<Vec<f32>> {
        let mut hidden = vec![0.0_f32; self.cols];
        let mut total = add_embedding(&self.embedding, prompt_tokens, 1.0, &mut hidden)?;
        total += add_embedding(
            &self.embedding,
            context_tokens,
            CONTEXT_WEIGHT,
            &mut hidden,
        )?;
        if total > 0.0 {
            for value in &mut hidden {
                *value /= total;
            }
        }
        Ok(hidden)
    }

    fn generate(
        &self,
        hidden: &mut [f32],
        scored: &mut Vec<(f32, u32)>,
        max_new: usize,
        lanes: usize,
        policy: &SpeechPolicy,
    ) -> Result<(Vec<GeneratedToken>, String)> {
        let mut generated = Vec::new();
        let mut used = Vec::new();
        let mut answer_bytes = Vec::new();
        let mut reply = String::new();
        for _ in 0..max_new {
            let Some((score, id)) = legacy_select_best(scored, &used) else {
                break;
            };
            if self.is_stop(id) {
                break;
            }
            let text = token_text(&self.vocab, id, &self.codec);
            reply.push_str(&text);
            let raw = self
                .vocab
                .get(id as usize)
                .and_then(|token| self.codec.raw_bytes(token))
                .unwrap_or_default();
            answer_bytes.extend_from_slice(&raw);
            generated.push(GeneratedToken { id, text, score });
            used.push(id);
            let row = usize::try_from(id)
                .map_err(|_| NeuroError::Format("generated id overflow".to_owned()))?;
            if row < self.embedding.rows {
                let start = row.saturating_mul(self.cols);
                for (col, value) in hidden.iter_mut().enumerate() {
                    let trit = self.embedding.matrix.get(start.saturating_add(col));
                    *value = BLEND.mul_add(f32::from(trit), (1.0 - BLEND) * *value);
                }
            }
            *scored = self.logits(hidden, &used, lanes);
            penalize_scored(policy, &self.vocab, &self.codec, scored, &reply);
        }
        Ok((generated, String::from_utf8_lossy(&answer_bytes).into_owned()))
    }

    pub fn complete(&self, root: &Path, query: &str, max_new: usize) -> Result<AskResult> {
        if query.trim().is_empty() {
            return Err(NeuroError::Model("query must not be empty".to_owned()));
        }
        let prepared = prepare(root, query);
        let policy = prepared.policy.bind_vocabulary(&self.vocab);
        let templated = chatml_prompt_with_system(&prepared.system_prompt, query);
        let prompt_tokens = tokenize(templated.as_bytes(), &self.lookup, MAX_PROMPT_TOKENS);
        if prompt_tokens.is_empty() {
            return Err(NeuroError::Model("query produced no tokens".to_owned()));
        }
        let clipped: String = prepared
            .grounding
            .chars()
            .take(MAX_CONTEXT_BYTES)
            .collect();
        let context_tokens = tokenize(
            clipped.as_bytes(),
            &self.lookup,
            MAX_CONTEXT_TOKENS,
        );
        let mut hidden = self.build_hidden(&prompt_tokens, &context_tokens)?;
        let dispatch = plan(1);
        let mut scored = self.logits(&hidden, &[], dispatch.lanes);
        penalize_scored(&policy, &self.vocab, &self.codec, &mut scored, "");
        let top = top_entries(&self.vocab, scored.clone(), &self.codec);
        let top: Vec<GeneratedToken> = top
            .into_iter()
            .map(|(score, id, text)| GeneratedToken { id, text, score })
            .collect();
        let (generated, answer) =
            self.generate(&mut hidden, &mut scored, max_new, dispatch.lanes, &policy)?;
        let _conflict = crate::ask_bridge::audit_and_persist(
            root,
            query,
            &prepared.report,
            &answer,
            AnswerProvenance::Decoder,
        );
        let vault_nodes = prepared.vault_nodes;
        let grounding = prepared.grounding;
        let contract = prepared.report.contract;
        Ok(AskResult {
            backend: backend_label(dispatch.backend),
            lanes: dispatch.lanes,
            prompt_tokens,
            context_tokens: context_tokens.len(),
            vault_nodes,
            grounding,
            contract,
            top,
            generated,
            answer,
        })
    }
}
