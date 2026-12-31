pub const AXES: usize = 7;
pub const PLANE_WORDS: usize = 4;
pub const PLANE_BITS: usize = 256;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BitPlane256 {
    words: [u64; PLANE_WORDS],
}

impl BitPlane256 {
    pub const fn empty() -> Self {
        Self {
            words: [0; PLANE_WORDS],
        }
    }

    pub const fn from_words(words: [u64; PLANE_WORDS]) -> Self {
        Self { words }
    }

    pub const fn words(self) -> [u64; PLANE_WORDS] {
        self.words
    }

    pub fn insert(&mut self, bit: usize) {
        if bit >= PLANE_BITS {
            return;
        }
        if let Some(word) = self.words.get_mut(bit / 64) {
            *word |= 1_u64 << (bit % 64);
        }
    }

    pub fn contains(&self, bit: usize) -> bool {
        if bit >= PLANE_BITS {
            return false;
        }
        self.words
            .get(bit / 64)
            .is_some_and(|word| word & (1_u64 << (bit % 64)) != 0)
    }

    pub fn count(&self) -> usize {
        self.words
            .iter()
            .map(|word| usize::try_from(word.count_ones()).unwrap_or(0))
            .sum()
    }

    #[must_use]
    pub fn xor_plane(&self, other: &Self) -> Self {
        let mut words = [0_u64; PLANE_WORDS];
        for (out, (left, right)) in words
            .iter_mut()
            .zip(self.words.iter().zip(other.words.iter()))
        {
            *out = left ^ right;
        }
        Self { words }
    }

    pub fn union_assign(&mut self, other: &Self) {
        for (target, source) in self.words.iter_mut().zip(other.words.iter()) {
            *target |= source;
        }
    }

    pub fn xor_assign(&mut self, other: &Self) {
        for (target, source) in self.words.iter_mut().zip(other.words.iter()) {
            *target ^= source;
        }
    }

    pub fn resonance(&self, other: &Self) -> u32 {
        self.words
            .iter()
            .zip(other.words.iter())
            .map(|(left, right)| (left & right).count_ones())
            .sum()
    }
}

#[repr(align(64))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpikeState7D {
    pub planes: [BitPlane256; AXES],
}

impl Default for SpikeState7D {
    fn default() -> Self {
        Self::empty()
    }
}

impl SpikeState7D {
    pub const fn empty() -> Self {
        Self {
            planes: [BitPlane256::empty(); AXES],
        }
    }

    pub fn insert(&mut self, axis: usize, bit: usize) {
        if let Some(plane) = self.planes.get_mut(axis) {
            plane.insert(bit);
        }
    }

    pub fn contains(&self, axis: usize, bit: usize) -> bool {
        self.planes
            .get(axis)
            .is_some_and(|plane| plane.contains(bit))
    }

    pub fn union_assign(&mut self, other: &Self) {
        for (target, source) in self.planes.iter_mut().zip(other.planes.iter()) {
            target.union_assign(source);
        }
    }

    pub fn xor_assign(&mut self, other: &Self) {
        for (target, source) in self.planes.iter_mut().zip(other.planes.iter()) {
            target.xor_assign(source);
        }
    }

    #[must_use]
    pub fn xor_bind(&self, other: &Self) -> Self {
        let mut out = Self::empty();
        for (slot, (left, right)) in out
            .planes
            .iter_mut()
            .zip(self.planes.iter().zip(other.planes.iter()))
        {
            *slot = left.xor_plane(right);
        }
        out
    }

    #[must_use]
    pub fn galois_bind(&self, other: &Self) -> Self {
        let mut out = Self::empty();
        for (slot, (left, right)) in out
            .planes
            .iter_mut()
            .zip(self.planes.iter().zip(other.planes.iter()))
        {
            *slot = crate::galois256::gf_mul(*left, *right);
        }
        out
    }

    #[must_use]
    pub fn galois_inverse(&self) -> Self {
        let mut out = Self::empty();
        for (slot, plane) in out.planes.iter_mut().zip(self.planes.iter()) {
            *slot = crate::galois256::gf_inv(*plane).unwrap_or_else(crate::galois256::gf_zero);
        }
        out
    }

    #[must_use]
    pub fn bind_role(&self, role: u64) -> Self {
        self.galois_bind(&role_state(role))
    }

    pub fn axis_resonance(&self, other: &Self) -> [u32; AXES] {
        std::array::from_fn(|axis| {
            self.planes
                .get(axis)
                .zip(other.planes.get(axis))
                .map_or(0, |(left, right)| left.resonance(right))
        })
    }

    pub fn popcount_resonance(&self, other: &Self) -> u32 {
        self.axis_resonance(other).iter().sum()
    }

    pub fn active_bits(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for (axis, plane) in self.planes.iter().enumerate() {
            for (word_index, word) in plane.words().iter().enumerate() {
                let mut remaining = *word;
                while remaining != 0 {
                    let bit = remaining.trailing_zeros();
                    let bit_index = usize::try_from(bit).unwrap_or(0);
                    out.push(axis * PLANE_BITS + word_index * 64 + bit_index);
                    remaining &= remaining.wrapping_sub(1);
                }
            }
        }
        out
    }

    pub fn bundle_vote(states: &[Self]) -> Self {
        let mut out = Self::empty();
        if states.is_empty() {
            return out;
        }
        for axis in 0..AXES {
            for bit in 0..PLANE_BITS {
                let mut votes = 0_usize;
                for state in states {
                    if state.contains(axis, bit) {
                        votes += 1;
                    }
                }
                if votes.saturating_mul(2) > states.len() {
                    out.insert(axis, bit);
                }
            }
        }
        out
    }

    pub fn bundle_union(states: &[Self]) -> Self {
        let mut out = Self::empty();
        for state in states {
            out.union_assign(state);
        }
        out
    }
}

pub use crate::spike7d_hash::{role_state, token_state};

#[cfg(test)]
#[path = "spike7d_tests.rs"]
mod tests;
