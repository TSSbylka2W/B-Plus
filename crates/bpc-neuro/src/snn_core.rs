use crate::aligned_potentials::AlignedPotentials;
use crate::aligned_weights::AlignedWeights;
use crate::dual::{Dual, threshold_margin};
use crate::spike7d::{AXES, PLANE_BITS, SpikeState7D};

pub const INFERENCE_LAYER_SIZES: [usize; 6] = [1792, 1024, 1536, 1792, 1024, 2048];
pub const LEAK_DIVISOR: i16 = 4;
pub const LAYER_THRESHOLD: i16 = 48;
pub const INHIBITION_STRENGTH: i16 = 1;
pub const WEIGHT_LIMIT: i16 = 64;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ActiveMask {
    words: Vec<u64>,
}

pub struct ActiveBits<'a> {
    words: &'a [u64],
    word_index: usize,
    current: usize,
    remaining: u64,
}

impl Iterator for ActiveBits<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.remaining != 0 {
                let bit = self.remaining.trailing_zeros();
                self.remaining &= self.remaining.wrapping_sub(1);
                let offset = usize::try_from(bit).unwrap_or(0);
                return Some(self.current.saturating_mul(64).saturating_add(offset));
            }
            let word = *self.words.get(self.word_index)?;
            self.current = self.word_index;
            self.word_index = self.word_index.saturating_add(1);
            self.remaining = word;
        }
    }
}

impl ActiveMask {
    pub fn new(bits: usize) -> Self {
        Self {
            words: vec![0_u64; bits.div_ceil(64)],
        }
    }

    pub fn from_indices(bits: usize, indices: &[usize]) -> Self {
        let mut out = Self::new(bits);
        for &index in indices {
            out.insert(index);
        }
        out
    }

    pub fn from_spike_state(state: &SpikeState7D, bits: usize) -> Self {
        let mut out = Self::new(bits);
        for (axis, plane) in state.planes.iter().enumerate() {
            for (word_index, &word) in plane.words().iter().enumerate() {
                let mut remaining = word;
                while remaining != 0 {
                    let bit = usize::try_from(remaining.trailing_zeros()).unwrap_or(0);
                    let index = axis
                        .saturating_mul(PLANE_BITS)
                        .saturating_add(word_index.saturating_mul(64))
                        .saturating_add(bit);
                    if index < bits {
                        out.insert(index);
                    }
                    remaining &= remaining.wrapping_sub(1);
                }
            }
        }
        out
    }

    pub fn insert(&mut self, index: usize) {
        if let Some(slot) = self.words.get_mut(index / 64) {
            *slot |= 1_u64 << (index % 64);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|word| *word == 0)
    }

    pub fn iter(&self) -> ActiveBits<'_> {
        ActiveBits {
            words: &self.words,
            word_index: 0,
            current: 0,
            remaining: 0,
        }
    }

    pub fn to_indices(&self) -> Vec<usize> {
        self.iter().collect()
    }
}

impl<'a> IntoIterator for &'a ActiveMask {
    type Item = usize;
    type IntoIter = ActiveBits<'a>;

    fn into_iter(self) -> ActiveBits<'a> {
        self.iter()
    }
}

#[derive(Clone, Debug, Default)]
pub struct AsyncWave {
    pub layers: Vec<ActiveMask>,
    pub tick: u64,
}

impl AsyncWave {
    pub fn new(layer_count: usize) -> Self {
        Self {
            layers: vec![ActiveMask::default(); layer_count],
            tick: 0,
        }
    }

    pub fn seed_from_state(&mut self, state: &SpikeState7D, limit: usize) {
        if let Some(slot) = self.layers.first_mut() {
            *slot = ActiveMask::from_spike_state(state, limit);
        }
    }

    pub fn active(&self, layer: usize) -> Option<&ActiveMask> {
        self.layers.get(layer)
    }

    pub fn set_layer(&mut self, layer: usize, mask: ActiveMask) {
        if let Some(slot) = self.layers.get_mut(layer) {
            *slot = mask;
        }
    }

    pub fn advance(&mut self) {
        self.tick = self.tick.wrapping_add(1);
    }
}

#[derive(Clone, Debug)]
pub struct SnnLayer {
    pub inputs: usize,
    pub outputs: usize,
    pub weights: AlignedWeights,
    pub potentials: AlignedPotentials,
    pub threshold: i16,
    pub inhibitory: usize,
}

impl SnnLayer {
    pub fn new(inputs: usize, outputs: usize, seed: u64) -> Self {
        let inhibitory = if outputs >= 16 { outputs / 16 } else { 0 };
        Self {
            inputs,
            outputs,
            weights: AlignedWeights::new(inputs, outputs, seed),
            potentials: AlignedPotentials::new(outputs),
            threshold: LAYER_THRESHOLD,
            inhibitory,
        }
    }

    pub fn inhibitory_start(&self) -> usize {
        self.outputs.saturating_sub(self.inhibitory)
    }

    pub fn is_error_neuron(&self, index: usize) -> bool {
        index >= self.inhibitory_start() && index < self.outputs
    }

    pub fn margin_dual(&self, index: usize) -> Option<Dual> {
        let potential = self.potentials.get(index)?;
        Some(threshold_margin(potential, self.threshold))
    }

    pub fn margin_duals(&self) -> Vec<Dual> {
        self.potentials
            .iter()
            .map(|potential| threshold_margin(potential, self.threshold))
            .collect()
    }

    pub fn step(&mut self, pre_active: &[usize]) -> (Vec<usize>, Vec<i16>) {
        let mask = ActiveMask::from_indices(self.inputs, pre_active);
        let (active, scores) = crate::parallel_brain::parallel_layer_step(self, &mask);
        (active.to_indices(), scores)
    }
}

#[derive(Clone, Debug, Default)]
pub struct LayerTrace {
    pub pre: Vec<usize>,
    pub post: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct SpikeTrace {
    pub layers: Vec<LayerTrace>,
}

#[derive(Clone, Debug, Default)]
pub struct SnnOutput {
    pub logits: Vec<i16>,
    pub trace: SpikeTrace,
    pub tropical: i64,
    pub axis_resonance: [u32; AXES],
}

#[derive(Clone, Debug)]
pub struct SnnCore {
    pub layers: Vec<SnnLayer>,
    pub tick: u64,
}

impl Default for SnnCore {
    fn default() -> Self {
        Self::new()
    }
}

impl SnnCore {
    pub fn new() -> Self {
        Self::with_sizes(&INFERENCE_LAYER_SIZES)
    }

    pub fn with_sizes(sizes: &[usize]) -> Self {
        let mut layers = Vec::new();
        for (index, pair) in sizes.windows(2).enumerate() {
            if let (Some(&inputs), Some(&outputs)) = (pair.first(), pair.get(1)) {
                let seed = 0x517c_c1b7_2722_0a95_u64
                    .wrapping_add(crate::usize_to_u64(index).wrapping_mul(0x9e37_79b9_7f4a_7c15));
                layers.push(SnnLayer::new(inputs, outputs, seed));
            }
        }
        Self { layers, tick: 0 }
    }

    pub fn synapse_count(&self) -> usize {
        self.layers
            .iter()
            .map(|layer| layer.weights.len())
            .sum::<usize>()
    }

    pub fn output_size(&self) -> usize {
        self.layers.last().map_or(0, |layer| layer.outputs)
    }

    pub fn reset_state(&mut self) {
        for layer in &mut self.layers {
            layer.potentials.fill(0);
        }
        self.tick = 0;
    }

    pub fn forward(&mut self, input: &SpikeState7D) -> SnnOutput {
        crate::parallel_brain::parallel_forward(self, input)
    }
}

#[cfg(test)]
#[path = "snn_core_tests.rs"]
mod tests;
