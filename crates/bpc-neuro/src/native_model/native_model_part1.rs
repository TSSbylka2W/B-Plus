use super::{
    BpeTokenizer, BrainHeader, EPISODE_KIND, EPISODE_RESONANCE, Episode, File, NativeModel,
    NeuroError, Result, SpikeState7D, Synapse, TRANSITION_KIND, decode_episodes,
    decode_transitions, episode_hash, find_entry, find_token, load_planes, read_entry_payload,
    state_similarity,
};
impl NativeModel {
    pub fn load(
        file: &mut File,
        header: &BrainHeader,
        vocab: Vec<String>,
        merges: &[String],
    ) -> Result<Self> {
        let embed_planes = load_planes(file, header, "lsh.token_embd")?;
        let output_planes = load_planes(file, header, "lsh.output")?;
        if embed_planes.len() != vocab.len() || output_planes.len() != vocab.len() {
            return Err(NeuroError::Format(
                "lsh planes do not match vocab".to_owned(),
            ));
        }
        let transition_entry = find_entry(header, "synapse.transitions", TRANSITION_KIND)?;
        let transition_bytes = read_entry_payload(file, transition_entry)?;
        let transitions = decode_transitions(&transition_bytes)?;
        if transitions.len() != vocab.len() {
            return Err(NeuroError::Format(
                "transition table does not match vocab".to_owned(),
            ));
        }
        let episode_entry = find_entry(header, "braid.episodes", EPISODE_KIND)?;
        let episode_bytes = read_entry_payload(file, episode_entry)?;
        let episodes = decode_episodes(&episode_bytes, &embed_planes)?;
        let sft_decoder = match header
            .entries
            .iter()
            .find(|entry| entry.name == crate::sft_decoder::SFT_DECODER_NAME)
        {
            Some(entry) => {
                if entry.kind != crate::sft_decoder::SFT_DECODER_KIND {
                    return Err(NeuroError::Format("sft.decoder has wrong kind".to_owned()));
                }
                let payload = read_entry_payload(file, entry)?;
                if payload.get(..4) == Some(crate::sft_decoder::SFT_MAGIC.as_slice()) {
                    Some(crate::sft_decoder::SftDecoder::decode(&payload)?)
                } else {
                    None
                }
            }
            None => None,
        };
        let tokenizer = BpeTokenizer::new(vocab.clone(), merges);
        Ok(Self {
            tokenizer,
            codec: crate::vocab_tokens::TokenCodec::new(),
            embed_planes,
            output_planes,
            transitions,
            episodes,
            sft_decoder,
            im_end_id: find_token(&vocab, "<|im_end|>"),
            eos_id: find_token(&vocab, "<|endoftext|>"),
            vocab,
        })
    }

    pub fn synapses(&self, source: u32) -> &[Synapse] {
        usize::try_from(source)
            .ok()
            .and_then(|index| self.transitions.get(index))
            .map_or(&[], Vec::as_slice)
    }

    pub fn matches_episode(&self, prompt: &[u32], state: &SpikeState7D) -> Option<&Episode> {
        let hash = episode_hash(prompt);
        if let Some(episode) = self
            .episodes
            .iter()
            .find(|episode| episode.prompt_hash == hash && episode.prompt.len() == prompt.len())
        {
            return Some(episode);
        }
        let mut best: Option<(f32, &Episode)> = None;
        for episode in &self.episodes {
            let similarity = state_similarity(state, &episode.prompt_state);
            if similarity >= EPISODE_RESONANCE
                && best.is_none_or(|(current, _)| similarity > current)
            {
                best = Some((similarity, episode));
            }
        }
        best.map(|(_, episode)| episode)
    }

    pub fn vocab_len(&self) -> usize {
        self.vocab.len()
    }

    pub fn encode_text(&self, text: &str) -> Vec<u32> {
        self.tokenizer.encode(text)
    }

    pub fn decode_ids(&self, ids: &[u32]) -> String {
        crate::bpe_encode::decode_tokens(&self.vocab, &self.codec, ids)
    }
}
