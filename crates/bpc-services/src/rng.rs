#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FixedRng {
    state: u64,
}

impl FixedRng {
    pub const fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self { state }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut value = self.state;
        value ^= value >> 12;
        value ^= value << 25;
        value ^= value >> 27;
        self.state = value;
        value.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn next_in_range(&mut self, lower: i64, upper_exclusive: i64) -> i64 {
        let span = i128::from(upper_exclusive) - i128::from(lower);
        if span <= 1 {
            return lower;
        }
        let width = u128::try_from(span).unwrap_or(1);
        let offset = u128::from(self.next_u64()) % width;
        let value = i128::from(lower) + i128::try_from(offset).unwrap_or(0);
        i64::try_from(value).unwrap_or(lower)
    }

    pub fn fill(&mut self, output: &mut [u8]) {
        let mut chunks = output.chunks_exact_mut(8);
        for chunk in &mut chunks {
            chunk.copy_from_slice(&self.next_u64().to_le_bytes());
        }
        let remainder = chunks.into_remainder();
        if !remainder.is_empty() {
            let bytes = self.next_u64().to_le_bytes();
            remainder.copy_from_slice(&bytes[..remainder.len()]);
        }
    }
}
