use std::ops::{Index, IndexMut};

pub const WEIGHTS_PER_LINE: usize = 64;
const LCG_MULTIPLIER: u64 = 6_364_136_223_846_793_005;
const LCG_INCREMENT: u64 = 1_442_695_040_888_963_407;
const WEIGHT_SPAN: u64 = 17;

#[repr(align(64))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WeightLine {
    values: [i8; WEIGHTS_PER_LINE],
}

impl Default for WeightLine {
    fn default() -> Self {
        Self {
            values: [0_i8; WEIGHTS_PER_LINE],
        }
    }
}

impl WeightLine {
    pub fn values(&self) -> &[i8; WEIGHTS_PER_LINE] {
        &self.values
    }

    pub fn values_mut(&mut self) -> &mut [i8; WEIGHTS_PER_LINE] {
        &mut self.values
    }
}

#[repr(align(64))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SynapseShard {
    pub start: usize,
    pub len: usize,
    pub inputs: usize,
    pub lines: Vec<WeightLine>,
}

impl SynapseShard {
    fn new(start: usize, len: usize, inputs: usize) -> Self {
        Self {
            start,
            len,
            inputs,
            lines: vec![WeightLine::default(); inputs],
        }
    }

    pub fn line(&self, pre: usize) -> Option<&WeightLine> {
        if pre >= self.inputs {
            return None;
        }
        self.lines.get(pre)
    }

    pub fn line_mut(&mut self, pre: usize) -> Option<&mut WeightLine> {
        if pre >= self.inputs {
            return None;
        }
        self.lines.get_mut(pre)
    }

    pub fn weight(&self, pre: usize, local: usize) -> Option<i8> {
        if local >= self.len {
            return None;
        }
        self.line(pre)?.values().get(local).copied()
    }

    pub fn set_weight(&mut self, pre: usize, local: usize, value: i8) -> bool {
        if local >= self.len {
            return false;
        }
        let Some(line) = self.line_mut(pre) else {
            return false;
        };
        let Some(slot) = line.values_mut().get_mut(local) else {
            return false;
        };
        *slot = value;
        true
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AlignedWeights {
    inputs: usize,
    outputs: usize,
    shards: Vec<SynapseShard>,
}

impl AlignedWeights {
    fn build_shards(inputs: usize, outputs: usize) -> Vec<SynapseShard> {
        let count = outputs.div_ceil(WEIGHTS_PER_LINE);
        let mut shards = Vec::with_capacity(count);
        for index in 0..count {
            let start = index.saturating_mul(WEIGHTS_PER_LINE);
            let len = (outputs - start).min(WEIGHTS_PER_LINE);
            shards.push(SynapseShard::new(start, len, inputs));
        }
        shards
    }

    pub fn new(inputs: usize, outputs: usize, seed: u64) -> Self {
        let mut shards = Self::build_shards(inputs, outputs);
        let mut state = seed ^ 0x9e37_79b9_7f4a_7c15_u64;
        for pre in 0..inputs {
            for post in 0..outputs {
                state = state
                    .wrapping_mul(LCG_MULTIPLIER)
                    .wrapping_add(LCG_INCREMENT);
                let centered = i16::try_from(state % WEIGHT_SPAN).unwrap_or(0) - 8;
                let weight = i8::try_from(centered).unwrap_or(0);
                if let Some(shard) = shards.get_mut(post / WEIGHTS_PER_LINE) {
                    shard.set_weight(pre, post % WEIGHTS_PER_LINE, weight);
                }
            }
        }
        Self {
            inputs,
            outputs,
            shards,
        }
    }

    pub fn from_slice(inputs: usize, outputs: usize, values: &[i8]) -> Self {
        let mut shards = Self::build_shards(inputs, outputs);
        let mut cursor = 0_usize;
        for pre in 0..inputs {
            for post in 0..outputs {
                let Some(&weight) = values.get(cursor) else {
                    return Self {
                        inputs,
                        outputs,
                        shards,
                    };
                };
                cursor = cursor.saturating_add(1);
                if let Some(shard) = shards.get_mut(post / WEIGHTS_PER_LINE) {
                    shard.set_weight(pre, post % WEIGHTS_PER_LINE, weight);
                }
            }
        }
        Self {
            inputs,
            outputs,
            shards,
        }
    }

    pub fn inputs(&self) -> usize {
        self.inputs
    }

    pub fn outputs(&self) -> usize {
        self.outputs
    }

    pub fn len(&self) -> usize {
        self.inputs.saturating_mul(self.outputs)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn shards(&self) -> &[SynapseShard] {
        &self.shards
    }

    pub fn shards_mut(&mut self) -> &mut [SynapseShard] {
        &mut self.shards
    }

    pub fn get_pair(&self, pre: usize, post: usize) -> Option<i8> {
        if pre >= self.inputs || post >= self.outputs {
            return None;
        }
        let shard = self.shards.get(post / WEIGHTS_PER_LINE)?;
        shard.weight(pre, post % WEIGHTS_PER_LINE)
    }

    pub fn set_pair(&mut self, pre: usize, post: usize, value: i8) -> bool {
        if pre >= self.inputs || post >= self.outputs {
            return false;
        }
        let Some(shard) = self.shards.get_mut(post / WEIGHTS_PER_LINE) else {
            return false;
        };
        shard.set_weight(pre, post % WEIGHTS_PER_LINE, value)
    }

    pub fn get(&self, index: usize) -> Option<i8> {
        if index >= self.len() || self.outputs == 0 {
            return None;
        }
        let pre = index / self.outputs;
        let post = index % self.outputs;
        self.get_pair(pre, post)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut i8> {
        if index >= self.len() || self.outputs == 0 {
            return None;
        }
        let pre = index / self.outputs;
        let post = index % self.outputs;
        let shard = self.shards.get_mut(post / WEIGHTS_PER_LINE)?;
        let line = shard.lines.get_mut(pre)?;
        line.values_mut().get_mut(post % WEIGHTS_PER_LINE)
    }

    pub fn iter(&self) -> WeightIter<'_> {
        WeightIter {
            weights: self,
            pre: 0,
            post: 0,
        }
    }
}

pub struct WeightIter<'a> {
    weights: &'a AlignedWeights,
    pre: usize,
    post: usize,
}

impl Iterator for WeightIter<'_> {
    type Item = i8;

    fn next(&mut self) -> Option<Self::Item> {
        if self.pre >= self.weights.inputs || self.weights.outputs == 0 {
            return None;
        }
        let value = self.weights.get_pair(self.pre, self.post)?;
        self.post = self.post.saturating_add(1);
        if self.post >= self.weights.outputs {
            self.post = 0;
            self.pre = self.pre.saturating_add(1);
        }
        Some(value)
    }
}

impl Index<usize> for AlignedWeights {
    type Output = i8;

    fn index(&self, index: usize) -> &Self::Output {
        let pre = index / self.outputs;
        let post = index % self.outputs;
        &self.shards[post / WEIGHTS_PER_LINE].lines[pre].values[post % WEIGHTS_PER_LINE]
    }
}

impl IndexMut<usize> for AlignedWeights {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        let pre = index / self.outputs;
        let post = index % self.outputs;
        let shard = &mut self.shards[post / WEIGHTS_PER_LINE];
        &mut shard.lines[pre].values[post % WEIGHTS_PER_LINE]
    }
}
