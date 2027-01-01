use crate::brain_header::{BrainHeader, read_header, read_vocab};
use crate::legacy_model::LegacyModel;
use crate::native_ask::native_complete;
use crate::native_model::NativeModel;
use crate::{NeuroError, Result};
use std::fs::File;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedToken {
    pub id: u32,
    pub text: String,
    pub score: f32,
}

#[derive(Clone, Debug)]
pub struct AskResult {
    pub backend: &'static str,
    pub lanes: usize,
    pub prompt_tokens: Vec<u32>,
    pub context_tokens: usize,
    pub vault_nodes: usize,
    pub grounding: String,
    pub contract: String,
    pub top: Vec<GeneratedToken>,
    pub generated: Vec<GeneratedToken>,
    pub answer: String,
}

pub struct BrainModel {
    backend: ModelBackend,
}

enum ModelBackend {
    Native(Box<NativeModel>),
    Legacy(Box<LegacyModel>),
}

fn open_brain(path: &Path) -> Result<(File, BrainHeader, Vec<String>, Vec<String>)> {
    let mut file = File::open(path).map_err(|error| NeuroError::Io(error.to_string()))?;
    let header = read_header(&mut file)?;
    let vocab = read_vocab(&mut file, header.vocab_offset, header.vocab_len)?;
    let merges = if header.merges_len > 0 {
        read_vocab(&mut file, header.merges_offset, header.merges_len)?
    } else {
        Vec::new()
    };
    Ok((file, header, vocab, merges))
}

impl BrainModel {
    pub fn load(path: &Path) -> Result<Self> {
        let (mut file, header, vocab, merges) = open_brain(path)?;
        let has_native = header
            .entries
            .iter()
            .any(|entry| entry.name == "lsh.token_embd");
        if has_native
            && let Ok(model) = NativeModel::load(&mut file, &header, vocab.clone(), &merges)
        {
            return Ok(Self {
                backend: ModelBackend::Native(Box::new(model)),
            });
        }
        let legacy = LegacyModel::load(&mut file, &header, vocab)?;
        Ok(Self {
            backend: ModelBackend::Legacy(Box::new(legacy)),
        })
    }

    pub fn vocab_len(&self) -> usize {
        match &self.backend {
            ModelBackend::Native(model) => model.vocab.len(),
            ModelBackend::Legacy(model) => model.vocab_len(),
        }
    }

    pub fn complete(&self, root: &Path, query: &str, max_new: usize) -> Result<AskResult> {
        match &self.backend {
            ModelBackend::Native(model) => native_complete(model, root, query, max_new),
            ModelBackend::Legacy(model) => model.complete(root, query, max_new),
        }
    }

    pub fn complete_session(
        &self,
        session: &mut crate::ask_session::AskSession,
        root: &Path,
        query: &str,
        max_new: usize,
    ) -> Result<AskResult> {
        match &self.backend {
            ModelBackend::Native(model) => {
                crate::native_ask::native_complete_session(model, root, session, query, max_new)
            }
            ModelBackend::Legacy(model) => model.complete(root, query, max_new),
        }
    }
}

pub fn ask(brain: &Path, root: &Path, query: &str, max_new: usize) -> Result<AskResult> {
    let model = BrainModel::load(brain)?;
    model.complete(root, query, max_new)
}
