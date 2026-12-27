#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BitPlane {
    words: [u64; 4],
}

impl BitPlane {
    pub const fn empty() -> Self {
        Self { words: [0; 4] }
    }

    pub const fn from_words(words: [u64; 4]) -> Self {
        Self { words }
    }

    pub const fn words(self) -> [u64; 4] {
        self.words
    }

    pub fn insert(&mut self, index: usize) {
        if index < 256 {
            self.words[index / 64] |= 1_u64 << (index % 64);
        }
    }

    pub fn remove(&mut self, index: usize) {
        if index < 256 {
            self.words[index / 64] &= !(1_u64 << (index % 64));
        }
    }

    pub const fn contains(self, index: usize) -> bool {
        if index < 256 {
            return self.words[index / 64] & (1_u64 << (index % 64)) != 0;
        }
        false
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            words: [
                self.words[0] | other.words[0],
                self.words[1] | other.words[1],
                self.words[2] | other.words[2],
                self.words[3] | other.words[3],
            ],
        }
    }

    #[must_use]
    pub fn intersect(self, other: Self) -> Self {
        Self {
            words: [
                self.words[0] & other.words[0],
                self.words[1] & other.words[1],
                self.words[2] & other.words[2],
                self.words[3] & other.words[3],
            ],
        }
    }

    pub fn union_assign(&mut self, other: Self) {
        *self = self.union(other);
    }

    pub fn intersect_assign(&mut self, other: Self) {
        *self = self.intersect(other);
    }

    pub fn count(self) -> usize {
        self.words
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }

    pub const fn is_empty(self) -> bool {
        (self.words[0] | self.words[1] | self.words[2] | self.words[3]) == 0
    }

    pub fn iter(self) -> impl Iterator<Item = usize> {
        (0..256).filter(move |index| self.contains(*index))
    }

    pub fn to_bytes(self) -> [u8; 32] {
        let mut bytes = [0_u8; 32];
        for (chunk, word) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(self.words) {
            *chunk = word.to_le_bytes();
        }
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 32 {
            return None;
        }
        let mut words = [0_u64; 4];
        for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<8>().0) {
            *word = u64::from_le_bytes(*chunk);
        }
        Some(Self { words })
    }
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
        right.insert(3);
        right.insert(200);
        let intersection = left.intersect(right);
        assert_eq!(intersection.iter().collect::<Vec<_>>(), vec![3]);
        let decoded = BitPlane::from_bytes(&left.to_bytes());
        assert_eq!(decoded, Some(left));
        assert_eq!(left.count(), 2);
    }
}
