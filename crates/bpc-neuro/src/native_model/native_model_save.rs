use crate::brain_header::{
    BrainEntry, BrainHeader, header_size, read_header, read_vocab, write_header, write_vocab,
};
use crate::checksum::checksum64;
use crate::lsh_embed7d::{LSH_BITS, encode_lsh_payload};
use crate::native_model::{NativeModel, RawEpisode, encode_episodes, encode_transitions};
use crate::sft_decoder::{
    EMBED_DIM, HIDDEN_DIM, INPUT_DIM, SFT_DECODER_KIND, SFT_DECODER_NAME,
};
use crate::{NeuroError, Result, usize_to_u64};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

fn read_merges(path: &Path, header: &BrainHeader) -> Result<Vec<String>> {
    if header.merges_len == 0 {
        return Ok(Vec::new());
    }
    let mut file = File::open(path).map_err(|error| NeuroError::Io(error.to_string()))?;
    read_vocab(&mut file, header.merges_offset, header.merges_len)
}

struct Payloads {
    embed: Vec<u8>,
    output: Vec<u8>,
    transitions: Vec<u8>,
    episodes: Vec<u8>,
    decoder: Option<Vec<u8>>,
}

impl Payloads {
    fn build(model: &NativeModel) -> Result<Self> {
        let embed = encode_lsh_payload(&model.embed_planes, LSH_BITS)?;
        let output = encode_lsh_payload(&model.output_planes, LSH_BITS)?;
        let transitions = encode_transitions(&model.transitions)?;
        let raw: Vec<RawEpisode> = model
            .episodes
            .iter()
            .map(|episode| RawEpisode {
                prompt_hash: episode.prompt_hash,
                prompt: episode.prompt.clone(),
                response: episode.response.clone(),
            })
            .collect();
        let episodes = encode_episodes(&raw)?;
        let decoder = model
            .sft_decoder
            .as_ref()
            .map(|decoder| decoder.encode())
            .transpose()?;
        Ok(Self {
            embed,
            output,
            transitions,
            episodes,
            decoder,
        })
    }

    fn for_entry(&self, name: &str) -> Result<&[u8]> {
        match name {
            "lsh.token_embd" => Ok(&self.embed),
            "lsh.output" => Ok(&self.output),
            "synapse.transitions" => Ok(&self.transitions),
            "braid.episodes" => Ok(&self.episodes),
            SFT_DECODER_NAME => self
                .decoder
                .as_deref()
                .ok_or_else(|| NeuroError::Format("missing sft decoder payload".to_owned())),
            other => Err(NeuroError::Format(format!(
                "cannot save unknown brain entry {other}"
            ))),
        }
    }
}

fn decoder_entry(model: &NativeModel) -> Option<BrainEntry> {
    let decoder = model.sft_decoder.as_ref()?;
    Some(BrainEntry {
        name: SFT_DECODER_NAME.to_owned(),
        dims: vec![
            usize_to_u64(decoder.vocab_len()),
            usize_to_u64(EMBED_DIM),
            usize_to_u64(HIDDEN_DIM),
            usize_to_u64(INPUT_DIM),
        ],
        kind: SFT_DECODER_KIND,
        rows: usize_to_u64(decoder.vocab_len()),
        cols: usize_to_u64(HIDDEN_DIM),
        total_weights: usize_to_u64(decoder.w1.len() + decoder.w2.len()),
        kept_synapses: 0,
        threshold: 0.0,
        checksum: 0,
        data_offset: 0,
        data_len: 0,
    })
}

fn prepare_entries(header: &mut BrainHeader, model: &NativeModel) {
    if let Some(entry) = decoder_entry(model) {
        if let Some(slot) = header
            .entries
            .iter_mut()
            .find(|current| current.name == SFT_DECODER_NAME)
        {
            *slot = entry;
        } else {
            header.entries.push(entry);
        }
    }
    header.tensor_count = u32::try_from(header.entries.len()).unwrap_or(u32::MAX);
}

impl NativeModel {
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut file = File::open(path).map_err(|error| NeuroError::Io(error.to_string()))?;
        let source_header = read_header(&mut file)?;
        let merges = read_merges(path, &source_header)?;
        let payloads = Payloads::build(self)?;
        let mut vocab_blob = Vec::new();
        write_vocab(&mut vocab_blob, &self.vocab)?;
        let mut merges_blob = Vec::new();
        write_vocab(&mut merges_blob, &merges)?;
        let mut header = source_header;
        header.vocab_tokens = u32::try_from(self.vocab.len()).unwrap_or(u32::MAX);
        header.source_merges = u32::try_from(merges.len()).unwrap_or(u32::MAX);
        prepare_entries(&mut header, self);
        let header_len = header_size(&header)?;
        header.vocab_offset = header_len;
        header.vocab_len = usize_to_u64(vocab_blob.len());
        header.merges_offset = header_len.saturating_add(header.vocab_len);
        header.merges_len = usize_to_u64(merges_blob.len());
        let first_data = header.merges_offset.saturating_add(header.merges_len);
        let mut cursor = first_data;
        let mut ordered = Vec::with_capacity(header.entries.len());
        for entry in &mut header.entries {
            let bytes = payloads.for_entry(&entry.name)?;
            entry.checksum = checksum64(bytes);
            entry.data_offset = cursor;
            entry.data_len = usize_to_u64(bytes.len());
            cursor = cursor.saturating_add(entry.data_len);
            ordered.push(bytes.to_vec());
        }
        header.total_stored_bytes = cursor.saturating_sub(header_len);
        let output = File::create(path).map_err(|error| NeuroError::Io(error.to_string()))?;
        let mut writer = BufWriter::new(output);
        write_header(&mut writer, &header)?;
        writer
            .write_all(&vocab_blob)
            .map_err(|error| NeuroError::Io(error.to_string()))?;
        writer
            .write_all(&merges_blob)
            .map_err(|error| NeuroError::Io(error.to_string()))?;
        for bytes in &ordered {
            writer
                .write_all(bytes)
                .map_err(|error| NeuroError::Io(error.to_string()))?;
        }
        writer
            .flush()
            .map_err(|error| NeuroError::Io(error.to_string()))
    }
}
