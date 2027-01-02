use crate::error::BackendError;
use bpc_rt::ExecutablePage;
use std::collections::HashMap;

pub const HOT_PATTERN_THRESHOLD: u32 = 32;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JitOp {
    Add,
    Sub,
    Xor,
    Mul,
}

impl JitOp {
    #[cfg(windows)]
    pub const fn code(self) -> &'static [u8] {
        match self {
            Self::Add => &[0x48, 0x89, 0xC8, 0x48, 0x01, 0xD0, 0xC3],
            Self::Sub => &[0x48, 0x89, 0xC8, 0x48, 0x29, 0xD0, 0xC3],
            Self::Xor => &[0x48, 0x89, 0xC8, 0x48, 0x31, 0xD0, 0xC3],
            Self::Mul => &[0x48, 0x89, 0xC8, 0x48, 0x0F, 0xAF, 0xC2, 0xC3],
        }
    }

    #[cfg(unix)]
    pub const fn code(self) -> &'static [u8] {
        match self {
            Self::Add => &[0x48, 0x89, 0xF8, 0x48, 0x01, 0xF0, 0xC3],
            Self::Sub => &[0x48, 0x89, 0xF8, 0x48, 0x29, 0xF0, 0xC3],
            Self::Xor => &[0x48, 0x89, 0xF8, 0x48, 0x31, 0xF0, 0xC3],
            Self::Mul => &[0x48, 0x89, 0xF8, 0x48, 0x0F, 0xAF, 0xC6, 0xC3],
        }
    }
}

pub struct HotPatternCounter {
    counts: HashMap<JitOp, u32>,
}

impl HotPatternCounter {
    pub fn new() -> Self {
        Self {
            counts: HashMap::new(),
        }
    }

    pub fn record(&mut self, op: JitOp) -> bool {
        let count = self.counts.entry(op).or_insert(0);
        *count = count.saturating_add(1);
        *count == HOT_PATTERN_THRESHOLD
    }

    pub fn count(&self, op: JitOp) -> u32 {
        self.counts.get(&op).copied().unwrap_or(0)
    }

    pub fn is_hot(&self, op: JitOp) -> bool {
        self.count(op) >= HOT_PATTERN_THRESHOLD
    }
}

impl Default for HotPatternCounter {
    fn default() -> Self {
        Self::new()
    }
}

pub struct MicroJit {
    counter: HotPatternCounter,
    compiled: HashMap<JitOp, ExecutablePage>,
}

impl MicroJit {
    pub fn new() -> Self {
        Self {
            counter: HotPatternCounter::new(),
            compiled: HashMap::new(),
        }
    }

    pub fn run(&mut self, op: JitOp, first: u64, second: u64) -> Result<Option<u64>, BackendError> {
        let became_hot = self.counter.record(op);
        if !became_hot && !self.compiled.contains_key(&op) {
            return Ok(None);
        }
        if became_hot
            && let std::collections::hash_map::Entry::Vacant(slot) = self.compiled.entry(op)
        {
            let page = ExecutablePage::from_code(op.code()).map_err(|error| {
                BackendError::new(format!("micro-jit allocation failed: {error}"))
            })?;
            slot.insert(page);
        }
        let value = self
            .compiled
            .get(&op)
            .map(|page| page.call_binary(first, second));
        Ok(value)
    }

    pub fn compiled_count(&self) -> usize {
        self.compiled.len()
    }

    pub fn count(&self, op: JitOp) -> u32 {
        self.counter.count(op)
    }
}

impl Default for MicroJit {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{HOT_PATTERN_THRESHOLD, HotPatternCounter, JitOp, MicroJit};

    #[test]
    fn threshold_is_at_least_32_repeats() {
        let mut counter = HotPatternCounter::new();
        for _ in 1..HOT_PATTERN_THRESHOLD {
            assert!(!counter.record(JitOp::Add));
        }
        assert!(counter.record(JitOp::Add));
        assert!(!counter.record(JitOp::Add));
        assert!(counter.is_hot(JitOp::Add));
        assert!(!counter.is_hot(JitOp::Sub));
    }

    #[test]
    fn cold_pattern_does_not_compile() {
        let mut jit = MicroJit::new();
        for _ in 0..HOT_PATTERN_THRESHOLD - 1 {
            assert_eq!(jit.run(JitOp::Xor, 7, 3), Ok(None));
        }
        assert_eq!(jit.compiled_count(), 0);
    }

    #[test]
    fn hot_pattern_compiles_and_executes_all_ops() {
        let mut jit = MicroJit::new();
        for _ in 0..HOT_PATTERN_THRESHOLD - 1 {
            assert_eq!(jit.run(JitOp::Add, 1, 2), Ok(None));
        }
        assert_eq!(jit.run(JitOp::Add, 40, 2), Ok(Some(42)));
        assert_eq!(jit.compiled_count(), 1);
        for _ in 0..HOT_PATTERN_THRESHOLD - 1 {
            assert_eq!(jit.run(JitOp::Sub, 1, 1), Ok(None));
        }
        assert_eq!(jit.run(JitOp::Sub, 40, 2), Ok(Some(38)));
        for _ in 0..HOT_PATTERN_THRESHOLD - 1 {
            assert_eq!(jit.run(JitOp::Xor, 1, 1), Ok(None));
        }
        assert_eq!(jit.run(JitOp::Xor, 0b1100, 0b1010), Ok(Some(0b0110)));
        for _ in 0..HOT_PATTERN_THRESHOLD - 1 {
            assert_eq!(jit.run(JitOp::Mul, 1, 1), Ok(None));
        }
        assert_eq!(jit.run(JitOp::Mul, 6, 7), Ok(Some(42)));
        assert_eq!(jit.compiled_count(), 4);
    }
}
