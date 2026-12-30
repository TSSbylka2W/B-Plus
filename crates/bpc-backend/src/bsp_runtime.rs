use crate::bitmask_ring::BitmaskRing;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::thread;

pub const SOMA_THREADS: usize = 44;
pub const BITPLANE_WORDS: usize = 4;
pub const NUM_WORDS: usize = SOMA_THREADS * BITPLANE_WORDS;
pub const REGION_ALIGNMENT: usize = 64;

#[repr(align(64))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BitPlane256 {
    pub words: [u64; BITPLANE_WORDS],
}

impl BitPlane256 {
    pub fn from_slice(values: &[u8]) -> Self {
        let mut words = [0_u64; BITPLANE_WORDS];
        for (index, slot) in values.iter().take(32).enumerate() {
            let word = index / 8;
            let shift = (index % 8) * 8;
            words[word] |= u64::from(*slot) << shift;
        }
        Self { words }
    }
    pub fn bytes(&self) -> [u8; 32] {
        let mut bytes = [0_u8; 32];
        for (word_index, word) in self.words.iter().enumerate() {
            let raw = word.to_le_bytes();
            for (offset, byte) in raw.iter().enumerate() {
                let index = word_index * 8 + offset;
                if let Some(slot) = bytes.get_mut(index) {
                    *slot = *byte;
                }
            }
        }
        bytes
    }
    pub fn weighted_saturating_add(&mut self, weight: u8, delta: u8) {
        let increment = u64::from(weight).saturating_mul(u64::from(delta)).min(255);
        let increment = increment as u8;
        let mut bytes = self.bytes();
        for byte in &mut bytes {
            *byte = byte.saturating_add(increment);
        }
        *self = Self::from_slice(&bytes);
    }
    pub fn weighted_saturating_sub(&mut self, weight: u8, delta: u8) {
        let decrement = u64::from(weight).saturating_mul(u64::from(delta)).min(255);
        let decrement = decrement as u8;
        let mut bytes = self.bytes();
        for byte in &mut bytes {
            *byte = byte.saturating_sub(decrement);
        }
        *self = Self::from_slice(&bytes);
    }
    pub fn combine_saturating(&mut self, other: Self) {
        let mut bytes = self.bytes();
        let incoming = other.bytes();
        for (slot, value) in bytes.iter_mut().zip(incoming) {
            *slot = slot.saturating_add(value);
        }
        *self = Self::from_slice(&bytes);
    }
    pub fn popcount(&self) -> u32 {
        self.words.iter().map(|word| word.count_ones()).sum()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PackedU4 {
    pub bytes: [u8; 16],
}

impl PackedU4 {
    pub fn pack(lanes: [u8; 32]) -> Self {
        Self {
            bytes: bpc_rt::pack_u4(&lanes),
        }
    }
    pub fn unpack(&self) -> [u8; 32] {
        bpc_rt::unpack_u4(&self.bytes)
    }
    pub fn swar_saturating_add(&mut self, delta: u8) {
        bpc_rt::sat_add_u4(&mut self.bytes, delta);
    }
    pub fn swar_saturating_sub(&mut self, delta: u8) {
        bpc_rt::sat_sub_u4(&mut self.bytes, delta);
    }
}

struct SpinBarrier {
    count: AtomicUsize,
    generation: AtomicU64,
}

impl SpinBarrier {
    fn new() -> Self {
        Self {
            count: AtomicUsize::new(0),
            generation: AtomicU64::new(0),
        }
    }
    fn current(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
    fn wait(&self, expected: u64, workers: usize) {
        let arrived = self.count.fetch_add(1, Ordering::AcqRel).saturating_add(1);
        if arrived == workers.max(1) {
            self.count.store(0, Ordering::Release);
            self.generation.fetch_add(1, Ordering::Release);
            return;
        }
        while self.generation.load(Ordering::Acquire) == expected {
            std::hint::spin_loop();
        }
    }
}

pub struct BspScheduler {
    pub workers: usize,
    pub states: Vec<BitPlane256>,
    pub buffers: [Vec<AtomicU64>; 2],
    pub active: BitmaskRing,
    phase1: SpinBarrier,
    phase2: SpinBarrier,
    pub generation: AtomicU64,
    pub flushed: AtomicU64,
}

mod bsp_runtime_ext1;

#[cfg(test)]
mod tests {
    use super::{BitPlane256, BspScheduler, PackedU4, SOMA_THREADS};

    #[test]
    fn saturating_weighted_add_packs_bytes() {
        let mut plane = BitPlane256::from_slice(&[0x0f, 0xf0, 1, 2, 3, 4, 5, 6]);
        plane.weighted_saturating_add(2, 10);
        let bytes = plane.bytes();
        assert_eq!(bytes[0], 0x23);
        assert_eq!(bytes[1], 0xff);
        assert_eq!(bytes[2], 21);
        assert_eq!(bytes[31], 20);
        plane.weighted_saturating_sub(1, 20);
        assert_eq!(plane.bytes()[0], 0x0f);
        assert_eq!(plane.bytes()[1], 0xeb);
    }

    #[test]
    fn packed_u4_swar_roundtrips_and_saturates() {
        let mut lanes = [0_u8; 32];
        for (index, lane) in lanes.iter_mut().enumerate() {
            *lane = u8::try_from(index % 16).unwrap_or(0);
        }
        let mut packed = PackedU4::pack(lanes);
        assert_eq!(packed.unpack(), lanes);
        packed.swar_saturating_add(5);
        let upper = packed.unpack();
        assert_eq!(upper[0], 5);
        assert_eq!(upper[15], 15);
        assert_eq!(upper[16], 5);
        packed.swar_saturating_sub(15);
        assert!(packed.unpack().iter().all(|lane| *lane == 0));
    }

    #[test]
    fn two_phase_scheduler_flushes_all_masks_without_locks() {
        let mut scheduler = BspScheduler::new();
        scheduler.run_ticks(3, 5);
        assert_eq!(
            scheduler.flushed.load(std::sync::atomic::Ordering::Acquire),
            3
        );
        assert_eq!(scheduler.states.len(), SOMA_THREADS);
        assert!(scheduler.states.iter().any(|state| state.popcount() > 0));
        assert!(scheduler.active.active_count() > 0);
        assert!(scheduler.active.active_count() <= SOMA_THREADS);
        let mut visited = 0_usize;
        scheduler.active.for_each_active(|worker| {
            assert!(worker < SOMA_THREADS);
            visited = visited.saturating_add(1);
        });
        assert_eq!(visited, scheduler.active.active_count());
    }

    #[test]
    fn scheduler_accepts_planned_worker_count() {
        let mut scheduler = BspScheduler::with_workers(8);
        scheduler.run_ticks(2, 3);
        assert_eq!(scheduler.workers, 8);
        assert_eq!(scheduler.states.len(), 8);
        assert_eq!(
            scheduler.flushed.load(std::sync::atomic::Ordering::Acquire),
            2
        );
        assert!(scheduler.states.iter().any(|state| state.popcount() > 0));
        assert!(scheduler.active.active_count() <= 8);
    }
}
