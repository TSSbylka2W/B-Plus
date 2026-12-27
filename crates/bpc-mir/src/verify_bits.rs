const WORDS: usize = 4;
const CAPACITY: usize = WORDS * 64;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BitMask256 {
    words: [u64; WORDS],
}

impl BitMask256 {
    pub const fn empty() -> Self {
        Self { words: [0; WORDS] }
    }

    pub const fn full() -> Self {
        Self {
            words: [u64::MAX; WORDS],
        }
    }

    pub fn insert(&mut self, index: usize) -> bool {
        if index >= CAPACITY {
            return false;
        }
        self.words[index / 64] |= 1_u64 << (index % 64);
        true
    }

    pub fn remove(&mut self, index: usize) {
        if index < CAPACITY {
            self.words[index / 64] &= !(1_u64 << (index % 64));
        }
    }

    pub fn contains(self, index: usize) -> bool {
        index < CAPACITY && (self.words[index / 64] >> (index % 64)) & 1 != 0
    }

    pub fn union_with(&mut self, other: Self) {
        for (slot, value) in self.words.iter_mut().zip(other.words) {
            *slot |= value;
        }
    }

    pub fn intersect_with(&mut self, other: Self) {
        for (slot, value) in self.words.iter_mut().zip(other.words) {
            *slot &= value;
        }
    }

    pub fn is_empty(self) -> bool {
        self.words.iter().all(|word| *word == 0)
    }

    pub fn iter(self) -> impl Iterator<Item = usize> {
        (0..WORDS).flat_map(move |word| {
            (0..64).filter_map(move |bit| {
                if (self.words[word] >> bit) & 1 == 0 {
                    None
                } else {
                    Some(word * 64 + bit)
                }
            })
        })
    }
}
