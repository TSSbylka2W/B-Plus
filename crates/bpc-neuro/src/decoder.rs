use crate::snn_core::SnnCore;
use crate::tokenizer::Tokenizer;
use crate::trainer::context_state;

pub use crate::decoder_mask::TransitionMask;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decoded {
    pub tokens: Vec<u32>,
    pub text: String,
}

pub struct SpikeDecoder<'a> {
    pub core: &'a mut SnnCore,
    pub tokenizer: &'a Tokenizer,
    pub mask: &'a TransitionMask,
}

impl<'a> SpikeDecoder<'a> {
    pub fn new(core: &'a mut SnnCore, tokenizer: &'a Tokenizer, mask: &'a TransitionMask) -> Self {
        Self {
            core,
            tokenizer,
            mask,
        }
    }

    pub fn next_token(&mut self, prompt: &[u32]) -> Option<u32> {
        let state = context_state(self.tokenizer, prompt);
        let output = self.core.forward(&state);
        self.mask.best_next(prompt.last().copied(), &output.logits)
    }

    pub fn decode(&mut self, prompt: &[u32], max_new: usize) -> Decoded {
        let mut context = prompt.to_vec();
        let mut generated = Vec::new();
        for _ in 0..max_new {
            let Some(token) = self.next_token(&context) else {
                break;
            };
            if self.tokenizer.token_str(token) == Some("<eos>") {
                break;
            }
            context.push(token);
            generated.push(token);
        }
        let text = self.tokenizer.decode(&generated);
        Decoded {
            tokens: generated,
            text,
        }
    }
}

#[cfg(test)]
#[path = "decoder_tests.rs"]
mod tests;
