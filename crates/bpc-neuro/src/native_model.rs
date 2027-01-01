use crate::bpe_encode::BpeTokenizer;
use crate::brain_header::{BrainEntry, BrainHeader};
use crate::checksum::checksum64;
use crate::lsh_embed7d::{LSH_KIND, decode_lsh_payload};
use crate::refractory_7d::state_similarity;
use crate::sft_decoder::SftDecoder;
use crate::spike7d::SpikeState7D;
use crate::{NeuroError, Result, usize_to_u64};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

pub const TRANSITION_KIND: u32 = 0x7D00_0002;
pub const EPISODE_KIND: u32 = 0x7D00_0003;
pub const MAX_SYNAPSES: usize = 32;
const TRANSITION_MAGIC: [u8; 4] = *b"TRN7";
const EPISODE_MAGIC: [u8; 4] = *b"EPI7";
const EPISODE_RESONANCE: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Synapse {
    pub dst: u32,
    pub weight: i16,
    pub op: i8,
}

#[derive(Clone, Debug)]
pub struct RawEpisode {
    pub prompt_hash: u64,
    pub prompt: Vec<u32>,
    pub response: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Episode {
    pub prompt_hash: u64,
    pub prompt: Vec<u32>,
    pub response: Vec<u32>,
    pub prompt_state: SpikeState7D,
}

pub struct NativeModel {
    pub vocab: Vec<String>,
    pub tokenizer: BpeTokenizer,
    pub codec: crate::vocab_tokens::TokenCodec,
    pub embed_planes: Vec<SpikeState7D>,
    pub output_planes: Vec<SpikeState7D>,
    pub transitions: Vec<Vec<Synapse>>,
    pub episodes: Vec<Episode>,
    pub sft_decoder: Option<SftDecoder>,
    pub im_end_id: Option<u32>,
    pub eos_id: Option<u32>,
}

pub fn episode_hash(ids: &[u32]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for id in ids {
        for byte in id.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

pub fn context_state(planes: &[SpikeState7D], ids: &[u32]) -> SpikeState7D {
    let mut state = SpikeState7D::empty();
    for (position, id) in ids.iter().enumerate() {
        let index = usize::try_from(*id).unwrap_or(usize::MAX);
        if let Some(entry) = planes.get(index) {
            let role = usize_to_u64(position).wrapping_add(1);
            state.xor_assign(&entry.bind_role(role));
        }
    }
    state
}

struct Cursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        let end = self
            .position
            .checked_add(length)
            .ok_or_else(|| NeuroError::Format("payload offset overflow".to_owned()))?;
        let slice = self
            .bytes
            .get(self.position..end)
            .ok_or_else(|| NeuroError::Format("payload is truncated".to_owned()))?;
        self.position = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32> {
        let (chunk, _) = self.take(4)?.as_chunks::<4>();
        Ok(u32::from_le_bytes(chunk[0]))
    }

    fn u64(&mut self) -> Result<u64> {
        let (chunk, _) = self.take(8)?.as_chunks::<8>();
        Ok(u64::from_le_bytes(chunk[0]))
    }

    fn i16(&mut self) -> Result<i16> {
        let (chunk, _) = self.take(2)?.as_chunks::<2>();
        Ok(i16::from_le_bytes(chunk[0]))
    }

    fn finish(&self) -> Result<()> {
        if self.position == self.bytes.len() {
            Ok(())
        } else {
            Err(NeuroError::Format("payload has trailing bytes".to_owned()))
        }
    }
}

fn push_u32(out: &mut Vec<u8>, value: usize) -> Result<()> {
    let small = u32::try_from(value)
        .map_err(|_| NeuroError::Format("brain value exceeds u32".to_owned()))?;
    out.extend_from_slice(&small.to_le_bytes());
    Ok(())
}

pub fn encode_transitions(transitions: &[Vec<Synapse>]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(&TRANSITION_MAGIC);
    push_u32(&mut out, transitions.len())?;
    for synapses in transitions {
        let count = u16::try_from(synapses.len())
            .map_err(|_| NeuroError::Format("too many synapses per token".to_owned()))?;
        out.extend_from_slice(&count.to_le_bytes());
        for synapse in synapses {
            out.extend_from_slice(&synapse.dst.to_le_bytes());
            out.extend_from_slice(&synapse.weight.to_le_bytes());
            out.push(synapse.op.to_ne_bytes()[0]);
            out.push(0);
        }
    }
    Ok(out)
}

pub fn decode_transitions(bytes: &[u8]) -> Result<Vec<Vec<Synapse>>> {
    if bytes.get(..4) != Some(TRANSITION_MAGIC.as_slice()) {
        return Err(NeuroError::Format("not a TRN7 payload".to_owned()));
    }
    let mut cursor = Cursor::new(bytes);
    let _ = cursor.take(4)?;
    let count = usize::try_from(cursor.u32()?)
        .map_err(|_| NeuroError::Format("transition count overflow".to_owned()))?;
    let mut table = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let (pair, _) = cursor.take(2)?.as_chunks::<2>();
        let entries = usize::from(u16::from_le_bytes(pair[0]));
        let mut synapses = Vec::with_capacity(entries);
        for _ in 0..entries {
            let dst = cursor.u32()?;
            let weight = cursor.i16()?;
            let op = i8::from_ne_bytes([cursor.take(1)?[0]]);
            let _reserved = cursor.take(1)?;
            synapses.push(Synapse { dst, weight, op });
        }
        table.push(synapses);
    }
    cursor.finish()?;
    Ok(table)
}

pub fn encode_episodes(episodes: &[RawEpisode]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(&EPISODE_MAGIC);
    push_u32(&mut out, episodes.len())?;
    for episode in episodes {
        out.extend_from_slice(&episode.prompt_hash.to_le_bytes());
        push_u32(&mut out, episode.prompt.len())?;
        for id in &episode.prompt {
            out.extend_from_slice(&id.to_le_bytes());
        }
        push_u32(&mut out, episode.response.len())?;
        for id in &episode.response {
            out.extend_from_slice(&id.to_le_bytes());
        }
    }
    Ok(out)
}

fn decode_episode(cursor: &mut Cursor<'_>, planes: &[SpikeState7D]) -> Result<Episode> {
    let prompt_hash = cursor.u64()?;
    let prompt_len = usize::try_from(cursor.u32()?)
        .map_err(|_| NeuroError::Format("episode prompt overflow".to_owned()))?;
    let mut prompt = Vec::with_capacity(prompt_len.min(4096));
    for _ in 0..prompt_len {
        prompt.push(cursor.u32()?);
    }
    let response_len = usize::try_from(cursor.u32()?)
        .map_err(|_| NeuroError::Format("episode response overflow".to_owned()))?;
    let mut response = Vec::with_capacity(response_len.min(4096));
    for _ in 0..response_len {
        response.push(cursor.u32()?);
    }
    let prompt_state = context_state(planes, &prompt);
    Ok(Episode {
        prompt_hash,
        prompt,
        response,
        prompt_state,
    })
}

pub fn decode_episodes(bytes: &[u8], planes: &[SpikeState7D]) -> Result<Vec<Episode>> {
    if bytes.get(..4) != Some(EPISODE_MAGIC.as_slice()) {
        return Err(NeuroError::Format("not an EPI7 payload".to_owned()));
    }
    let mut cursor = Cursor::new(bytes);
    let _ = cursor.take(4)?;
    let count = usize::try_from(cursor.u32()?)
        .map_err(|_| NeuroError::Format("episode count overflow".to_owned()))?;
    let mut episodes = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        episodes.push(decode_episode(&mut cursor, planes)?);
    }
    cursor.finish()?;
    Ok(episodes)
}

fn find_entry<'a>(header: &'a BrainHeader, name: &str, kind: u32) -> Result<&'a BrainEntry> {
    let entry = header
        .entries
        .iter()
        .find(|entry| entry.name == name)
        .ok_or_else(|| NeuroError::Format(format!("brain is missing {name}")))?;
    if entry.kind != kind {
        return Err(NeuroError::Format(format!("entry {name} has wrong kind")));
    }
    Ok(entry)
}

fn read_entry_payload(file: &mut File, entry: &BrainEntry) -> Result<Vec<u8>> {
    let length = usize::try_from(entry.data_len)
        .map_err(|_| NeuroError::Format("brain payload too large".to_owned()))?;
    let mut bytes = vec![0_u8; length];
    file.seek(SeekFrom::Start(entry.data_offset))
        .map_err(|error| NeuroError::Io(error.to_string()))?;
    file.read_exact(&mut bytes)
        .map_err(|error| NeuroError::Io(error.to_string()))?;
    if checksum64(&bytes) != entry.checksum {
        return Err(NeuroError::Format(
            "brain payload checksum mismatch".to_owned(),
        ));
    }
    Ok(bytes)
}

fn load_planes(file: &mut File, header: &BrainHeader, name: &str) -> Result<Vec<SpikeState7D>> {
    let entry = find_entry(header, name, LSH_KIND)?;
    let payload = read_entry_payload(file, entry)?;
    let (_cols, planes) = decode_lsh_payload(&payload)?;
    Ok(planes)
}

fn find_token(vocab: &[String], token: &str) -> Option<u32> {
    vocab
        .iter()
        .position(|item| item == token)
        .and_then(|index| u32::try_from(index).ok())
}
mod native_model_part1;
mod native_model_save;
