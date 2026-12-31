use crate::neuromod::NeuromodulatorState;
use crate::senses::{DeveloperTempo, SensoryEvent, SensoryKind};

pub const THOUGHT_DIM: usize = 8;
pub const MEMORY_SLOTS: usize = 3;
pub const MEMORY_DIM: usize = 4;
pub const TENSOR_DIM: usize = 10 + THOUGHT_DIM + MEMORY_SLOTS * MEMORY_DIM;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StateTensor {
    pub keystroke_delta: f32,
    pub idle_duration: f32,
    pub edit_velocity: f32,
    pub edit_sharpness: f32,
    pub arousal: f32,
    pub bonding: f32,
    pub dopamine: f32,
    pub serotonin: f32,
    pub endorphin: f32,
    pub human_context: f32,
    pub thought: [f32; THOUGHT_DIM],
    pub memory_trace: [[f32; MEMORY_DIM]; MEMORY_SLOTS],
}

fn millis_to_seconds(millis: u64) -> f32 {
    let seconds = u16::try_from((millis / 1000).min(600)).unwrap_or(600);
    let fraction = u16::try_from(millis % 1000).unwrap_or(0);
    f32::from(seconds) + f32::from(fraction) / 1000.0
}

fn small_u32(value: u32, cap: u16) -> f32 {
    let clamped = u16::try_from(value.min(u32::from(cap))).unwrap_or(cap);
    f32::from(clamped)
}

fn is_input_kind(kind: SensoryKind) -> bool {
    matches!(
        kind,
        SensoryKind::FileCreated | SensoryKind::FileModified | SensoryKind::DirectMessage
    )
}

fn input_moments(
    events: &[SensoryEvent],
    now_millis: u64,
) -> (Option<u64>, Option<u64>) {
    let mut times: Vec<u64> = events
        .iter()
        .filter(|event| is_input_kind(event.kind) && event.timestamp_millis <= now_millis)
        .map(|event| event.timestamp_millis)
        .collect();
    times.sort_unstable();
    let last = times.last().copied();
    let previous = times
        .len()
        .checked_sub(2)
        .and_then(|index| times.get(index).copied());
    (last, previous)
}

impl StateTensor {
    pub fn build(
        events: &[SensoryEvent],
        now_millis: u64,
        tempo: &DeveloperTempo,
        neuromod: &NeuromodulatorState,
        human_context: f32,
        thought: [f32; THOUGHT_DIM],
        memory_trace: [[f32; MEMORY_DIM]; MEMORY_SLOTS],
    ) -> Self {
        let (last, previous) = input_moments(events, now_millis);
        let keystroke_delta = match (last, previous) {
            (Some(current), Some(prior)) => millis_to_seconds(current.saturating_sub(prior)),
            _ => 0.0,
        };
        let idle_duration = last.map_or(0.0, |stamp| {
            millis_to_seconds(now_millis.saturating_sub(stamp))
        });
        let edit_velocity = small_u32(tempo.save_rate(now_millis), 60) / 60.0;
        let edit_sharpness = (small_u32(tempo.recent_save_rate(now_millis), 5) / 5.0).min(1.0);
        Self {
            keystroke_delta,
            idle_duration,
            edit_velocity,
            edit_sharpness,
            arousal: neuromod.arousal,
            bonding: neuromod.bonding,
            dopamine: neuromod.dopamine,
            serotonin: neuromod.serotonin,
            endorphin: neuromod.endorphin,
            human_context: human_context.clamp(0.0, 1.0),
            thought,
            memory_trace,
        }
    }

    pub fn to_vector(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(TENSOR_DIM);
        out.extend_from_slice(&[
            self.keystroke_delta,
            self.idle_duration,
            self.edit_velocity,
            self.edit_sharpness,
            self.arousal,
            self.bonding,
            self.dopamine,
            self.serotonin,
            self.endorphin,
            self.human_context,
        ]);
        out.extend_from_slice(&self.thought);
        for slot in &self.memory_trace {
            out.extend_from_slice(slot);
        }
        out
    }
}

fn hash_node(node: &bpc_vault::Node) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let joined = node.tags.join(" ");
    let bytes = node
        .title
        .bytes()
        .chain(node.body.bytes())
        .chain(joined.bytes());
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn hash_feature(hash: u64, shift: u32) -> f32 {
    let bits = (hash >> shift) & 0xffff;
    let small = u16::try_from(bits).unwrap_or(0);
    let unit = f32::from(small) / 65535.0;
    unit.mul_add(2.0, -1.0)
}

pub fn embed_memory(
    nodes: &[bpc_vault::Node],
) -> [[f32; MEMORY_DIM]; MEMORY_SLOTS] {
    let mut trace = [[0.0_f32; MEMORY_DIM]; MEMORY_SLOTS];
    for (slot, node) in trace.iter_mut().zip(nodes.iter()) {
        let hash = hash_node(node);
        slot[0] = hash_feature(hash, 0);
        slot[1] = hash_feature(hash, 16);
        slot[2] = hash_feature(hash, 32);
        slot[3] = hash_feature(hash, 48);
    }
    trace
}
