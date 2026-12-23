pub const BLOCKS_PER_GROUP: usize = 512;
pub const WORDS_PER_GROUP: usize = 8;
pub const GROUP_BYTES: usize = WORDS_PER_GROUP * 8;

pub struct BitmaskRing {
    words: Vec<u64>,
    group_summary: Vec<u64>,
    blocks: usize,
    active: usize,
}

impl BitmaskRing {
    pub fn new(blocks: usize) -> Self {
        let words = blocks.div_ceil(64);
        let groups = words.div_ceil(WORDS_PER_GROUP);
        Self {
            words: vec![0; words],
            group_summary: vec![0; groups.div_ceil(64)],
            blocks,
            active: 0,
        }
    }

    pub fn blocks(&self) -> usize {
        self.blocks
    }

    pub fn active_count(&self) -> usize {
        self.active
    }

    pub fn summary_bytes(&self) -> usize {
        self.words.len() * 8 + self.group_summary.len() * 8
    }

    pub fn is_active(&self, block: usize) -> bool {
        if block >= self.blocks {
            return false;
        }
        self.words
            .get(block / 64)
            .is_some_and(|word| word & (1_u64 << (block % 64)) != 0)
    }

    pub fn set(&mut self, block: usize) -> bool {
        if block >= self.blocks {
            return false;
        }
        let word_index = block / 64;
        let bit = 1_u64 << (block % 64);
        let Some(word) = self.words.get_mut(word_index) else {
            return false;
        };
        if *word & bit != 0 {
            return false;
        }
        *word |= bit;
        let group = word_index / WORDS_PER_GROUP;
        if let Some(marker) = self.group_summary.get_mut(group / 64) {
            *marker |= 1_u64 << (group % 64);
        }
        self.active = self.active.saturating_add(1);
        true
    }

    pub fn clear(&mut self, block: usize) -> bool {
        if block >= self.blocks {
            return false;
        }
        let word_index = block / 64;
        let bit = 1_u64 << (block % 64);
        let Some(word) = self.words.get_mut(word_index) else {
            return false;
        };
        if *word & bit == 0 {
            return false;
        }
        *word &= !bit;
        if *word == 0 {
            let group = word_index / WORDS_PER_GROUP;
            let start = group * WORDS_PER_GROUP;
            let end = (start + WORDS_PER_GROUP).min(self.words.len());
            let empty = self
                .words
                .get(start..end)
                .is_some_and(|part| part.iter().all(|value| *value == 0));
            if empty && let Some(marker) = self.group_summary.get_mut(group / 64) {
                *marker &= !(1_u64 << (group % 64));
            }
        }
        self.active = self.active.saturating_sub(1);
        true
    }

    pub fn for_each_active(&self, mut visit: impl FnMut(usize)) {
        for (summary_index, summary) in self.group_summary.iter().enumerate() {
            let mut groups = *summary;
            while groups != 0 {
                let group = summary_index * 64 + groups.trailing_zeros() as usize;
                groups &= groups - 1;
                let base = group * WORDS_PER_GROUP;
                let end = (base + WORDS_PER_GROUP).min(self.words.len());
                let Some(part) = self.words.get(base..end) else {
                    continue;
                };
                for (offset, word) in part.iter().enumerate() {
                    let mut bits = *word;
                    while bits != 0 {
                        let lane = bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        let block = (base + offset) * 64 + lane;
                        if block < self.blocks {
                            visit(block);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BLOCKS_PER_GROUP, BitmaskRing, GROUP_BYTES};

    const BLOCKS: usize = 10_240;

    fn xorshift(state: &mut u32) -> u32 {
        let mut value = *state;
        value ^= value << 13;
        value ^= value >> 17;
        value ^= value << 5;
        *state = value;
        value
    }

    #[test]
    fn summary_is_64_bytes_per_512_blocks() {
        let ring = BitmaskRing::new(BLOCKS);
        let groups = BLOCKS / BLOCKS_PER_GROUP;
        assert_eq!(groups * GROUP_BYTES, 1_280);
        assert_eq!(ring.summary_bytes(), groups * GROUP_BYTES + 8);
    }

    #[test]
    fn sparse_visits_match_dense_scan() {
        let mut ring = BitmaskRing::new(BLOCKS);
        let mut dense = vec![0_u32; BLOCKS];
        let mut state = 0x1234_5678_u32;
        for (block, slot) in dense.iter_mut().enumerate() {
            let sample = xorshift(&mut state) & 255;
            if sample < 5 {
                ring.set(block);
                *slot = 1;
            }
        }
        let mut sparse_total = 0_u64;
        ring.for_each_active(|block| sparse_total += block as u64 * 3 + 1);
        let mut dense_total = 0_u64;
        for (block, value) in dense.iter().enumerate() {
            if *value == 1 {
                dense_total += block as u64 * 3 + 1;
            }
        }
        assert_eq!(sparse_total, dense_total);
        assert_eq!(
            ring.active_count(),
            dense.iter().filter(|v| **v == 1).count()
        );
    }

    #[test]
    fn set_clear_track_edges() {
        let mut ring = BitmaskRing::new(1_024);
        assert!(ring.set(0));
        assert!(!ring.set(0));
        assert!(ring.set(1_023));
        assert!(ring.clear(0));
        assert!(!ring.clear(0));
        assert!(!ring.is_active(0));
        assert!(ring.is_active(1_023));
        assert_eq!(ring.active_count(), 1);
        let mut visited = Vec::new();
        ring.for_each_active(|block| visited.push(block));
        assert_eq!(visited, vec![1_023]);
        assert!(!ring.set(1_024));
        assert!(!ring.clear(1_024));
    }

    #[test]
    fn partial_group_visits_and_clears() {
        let mut ring = BitmaskRing::new(44);
        assert!(ring.set(0));
        assert!(ring.set(43));
        let mut visited = Vec::new();
        ring.for_each_active(|block| visited.push(block));
        assert_eq!(visited, vec![0, 43]);
        assert!(ring.clear(0));
        assert!(ring.clear(43));
        assert_eq!(ring.active_count(), 0);
        let mut none = Vec::new();
        ring.for_each_active(|block| none.push(block));
        assert_eq!(none.len(), 0);
    }
}
