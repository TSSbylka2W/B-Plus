use crate::speech_policy::SpeechTempo;
use crate::state_tensor::{StateTensor, TENSOR_DIM};

pub const TEMPO_INPUT: usize = 3;
pub const CONTACT_INPUT: usize = 1;
pub const TEXT_BUCKETS: usize = 256;
pub const INPUT_DIM: usize = TENSOR_DIM + TEMPO_INPUT + CONTACT_INPUT + TEXT_BUCKETS;
pub const STEP_DIM: usize = 128;

fn fnv(seed: u64, bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ seed;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn text_buckets(text: &str, weight: f32, out: &mut [f32]) {
    for word in text.split(|ch: char| !ch.is_alphanumeric() && ch != '_') {
        if word.is_empty() {
            continue;
        }
        let lowered: String = word.chars().flat_map(char::to_lowercase).collect();
        let hash = fnv(0x51f2_7a19_u64, lowered.as_bytes());
        let bucket = usize::try_from(hash % u64::try_from(TEXT_BUCKETS).unwrap_or(1))
            .unwrap_or(0);
        let sign: f32 = if hash & (1_u64 << 63) == 0 { 1.0 } else { -1.0 };
        if let Some(slot) = out.get_mut(bucket) {
            *slot = sign.mul_add(weight, *slot);
        }
    }
    let norm = out.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > 1.0e-6 {
        for value in out.iter_mut() {
            *value /= norm;
        }
    }
}

fn tempo_index(tempo: SpeechTempo) -> usize {
    match tempo {
        SpeechTempo::Fast => 0,
        SpeechTempo::Calm => 1,
        SpeechTempo::Confess => 2,
    }
}

pub fn features(
    system: &str,
    user: &str,
    tensor: &StateTensor,
    tempo: SpeechTempo,
    playful_reproach: bool,
) -> Vec<f32> {
    let mut out = vec![0.0_f32; INPUT_DIM];
    for (slot, value) in out.iter_mut().zip(tensor.to_vector()) {
        *slot = value.clamp(-2.0, 3.0) * 0.5;
    }
    let tempo_slot = TENSOR_DIM + tempo_index(tempo);
    if let Some(slot) = out.get_mut(tempo_slot) {
        *slot = 1.0;
    }
    let contact_slot = TENSOR_DIM + TEMPO_INPUT;
    if playful_reproach
        && let Some(slot) = out.get_mut(contact_slot)
    {
        *slot = 1.0;
    }
    let mut buckets = vec![0.0_f32; TEXT_BUCKETS];
    text_buckets(system, 0.5, &mut buckets);
    text_buckets(user, 1.5, &mut buckets);
    for (target, value) in out
        .iter_mut()
        .skip(TENSOR_DIM + TEMPO_INPUT + CONTACT_INPUT)
        .zip(buckets)
    {
        *target = value;
    }
    out
}
