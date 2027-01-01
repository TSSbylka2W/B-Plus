pub const BITPLANE_BITS: usize = 512;
pub const BITPLANE_LEGACY_BYTES: usize = 64;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BitPlane {
    words: Vec<u64>,
}

impl BitPlane {
    pub fn empty() -> Self {
        Self { words: Vec::new() }
    }

    pub fn from_words(words: [u64; 8]) -> Self {
        Self::from_slice(&words)
    }

    pub fn from_slice(words: &[u64]) -> Self {
        let mut out = Self {
            words: words.to_vec(),
        };
        out.trim();
        out
    }

    pub fn words(&self) -> [u64; 8] {
        let mut out = [0_u64; 8];
        for (slot, word) in out.iter_mut().zip(&self.words) {
            *slot = *word;
        }
        out
    }

    fn trim(&mut self) {
        while self.words.last() == Some(&0) {
            self.words.pop();
        }
    }

    pub fn insert(&mut self, index: usize) {
        let word = index / 64;
        if self.words.len() <= word {
            self.words.resize(word.saturating_add(1), 0);
        }
        if let Some(slot) = self.words.get_mut(word) {
            *slot |= 1_u64 << (index % 64);
        }
    }

    pub fn remove(&mut self, index: usize) {
        let word = index / 64;
        if let Some(slot) = self.words.get_mut(word) {
            *slot &= !(1_u64 << (index % 64));
        }
        self.trim();
    }

    pub fn contains(&self, index: usize) -> bool {
        let word = index / 64;
        self.words
            .get(word)
            .is_some_and(|value| value & (1_u64 << (index % 64)) != 0)
    }

    fn combine(&self, other: &Self, union: bool) -> Self {
        let len = self.words.len().max(other.words.len());
        let mut words = Vec::with_capacity(len);
        for index in 0..len {
            let left = self.words.get(index).copied().unwrap_or(0);
            let right = other.words.get(index).copied().unwrap_or(0);
            words.push(if union { left | right } else { left & right });
        }
        Self::from_slice(&words)
    }

    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        self.combine(other, true)
    }

    #[must_use]
    pub fn intersect(&self, other: &Self) -> Self {
        self.combine(other, false)
    }

    pub fn union_assign(&mut self, other: &Self) {
        *self = self.union(other);
    }

    pub fn intersect_assign(&mut self, other: &Self) {
        *self = self.intersect(other);
    }

    pub fn count(&self) -> usize {
        self.words
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }

    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|word| *word == 0)
    }

    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.words
            .iter()
            .enumerate()
            .flat_map(|(word_index, word)| {
                let mut bits = *word;
                let mut out = Vec::new();
                while bits != 0 {
                    let bit = bits.trailing_zeros() as usize;
                    out.push(word_index.saturating_mul(64).saturating_add(bit));
                    bits &= bits.saturating_sub(1);
                }
                out
            })
    }

    pub fn to_padded_bytes(&self, bytes_len: usize) -> Vec<u8> {
        let mut bytes = vec![0_u8; bytes_len];
        for (index, chunk) in bytes.as_chunks_mut::<8>().0.iter_mut().enumerate() {
            let word = self.words.get(index).copied().unwrap_or(0);
            *chunk = word.to_le_bytes();
        }
        bytes
    }

    pub fn to_bytes(&self) -> [u8; BITPLANE_LEGACY_BYTES] {
        let mut bytes = [0_u8; BITPLANE_LEGACY_BYTES];
        for (index, chunk) in bytes.as_chunks_mut::<8>().0.iter_mut().enumerate() {
            let word = self.words.get(index).copied().unwrap_or(0);
            *chunk = word.to_le_bytes();
        }
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || !bytes.len().is_multiple_of(8) {
            return None;
        }
        let mut words = Vec::with_capacity(bytes.len() / 8);
        for chunk in bytes.as_chunks::<8>().0 {
            words.push(u64::from_le_bytes(*chunk));
        }
        Some(Self::from_slice(&words))
    }
}

pub fn plane_bytes_for_nodes(nodes: usize) -> usize {
    nodes.max(1).div_ceil(64).saturating_mul(8)
}

#[cfg(test)]
mod tests {
    use super::BitPlane;

    #[test]
    fn bitplane_intersects_and_roundtrips() {
        let mut left = BitPlane::empty();
        let mut right = BitPlane::empty();
        left.insert(3);
        left.insert(255);
        left.insert(511);
        right.insert(3);
        right.insert(200);
        let intersection = left.intersect(&right);
        assert_eq!(intersection.iter().collect::<Vec<_>>(), vec![3]);
        let decoded = BitPlane::from_bytes(&left.to_bytes());
        assert_eq!(decoded, Some(left));
        let legacy = BitPlane::from_bytes(&[0_u8; 32]);
        assert_eq!(legacy, Some(BitPlane::empty()));
    }

    #[test]
    fn bitplane_scales_past_512_nodes() {
        let mut plane = BitPlane::empty();
        plane.insert(70_000);
        plane.insert(999_999);
        assert!(plane.contains(70_000));
        assert!(plane.contains(999_999));
        let padded = plane.to_padded_bytes(125_000);
        let decoded = BitPlane::from_bytes(&padded);
        assert_eq!(decoded, Some(plane));
    }
}
