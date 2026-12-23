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
        let mut bytes = [0_u8; 16];
        for index in 0..16 {
            let low = lanes[index * 2] & 0x0f;
            let high = lanes[index * 2 + 1] & 0x0f;
            bytes[index] = low | (high << 4);
        }
        Self { bytes }
    }
    pub fn unpack(&self) -> [u8; 32] {
        let mut lanes = [0_u8; 32];
        for (index, byte) in self.bytes.iter().enumerate() {
            lanes[index * 2] = byte & 0x0f;
            lanes[index * 2 + 1] = (byte >> 4) & 0x0f;
        }
        lanes
    }
    pub fn swar_saturating_add(&mut self, delta: u8) {
        let add = delta.min(15);
        let mut lanes = self.unpack();
        for lane in &mut lanes {
            *lane = lane.saturating_add(add).min(15);
        }
        *self = Self::pack(lanes);
    }
    pub fn swar_saturating_sub(&mut self, delta: u8) {
        let sub = delta.min(15);
        let mut lanes = self.unpack();
        for lane in &mut lanes {
            *lane = lane.saturating_sub(sub);
        }
        *self = Self::pack(lanes);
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

impl BspScheduler {
    pub fn new() -> Self {
        Self::with_workers(SOMA_THREADS)
    }
    pub fn with_workers(workers: usize) -> Self {
        let workers = workers.clamp(1, 256);
        let words = workers.saturating_mul(BITPLANE_WORDS);
        let buffer = || (0..words).map(|_| AtomicU64::new(0)).collect();
        Self {
            workers,
            states: vec![BitPlane256::default(); workers],
            buffers: [buffer(), buffer()],
            active: BitmaskRing::new(workers),
            phase1: SpinBarrier::new(),
            phase2: SpinBarrier::new(),
            generation: AtomicU64::new(0),
            flushed: AtomicU64::new(0),
        }
    }
    pub fn run_ticks(&mut self, ticks: usize, seed: u8) {
        let workers = self.workers;
        for tick in 0..ticks {
            let parity = tick % 2;
            let read_parity = 1 - parity;
            let phase1_expected = self.phase1.current();
            let phase2_expected = self.phase2.current();
            let phase1 = &self.phase1;
            let phase2 = &self.phase2;
            let buffers = &self.buffers;
            let flushed = &self.flushed;
            let read = |slot: usize| {
                let base = slot.saturating_mul(BITPLANE_WORDS);
                let mut words = [0_u64; BITPLANE_WORDS];
                for (index, word) in words.iter_mut().enumerate() {
                    *word = buffers[read_parity]
                        .get(base.saturating_add(index))
                        .map_or(0, |cell| cell.load(Ordering::Acquire));
                }
                BitPlane256 { words }
            };
            let write = |slot: usize, mask: BitPlane256| {
                let base = slot.saturating_mul(BITPLANE_WORDS);
                for (index, word) in mask.words.iter().enumerate() {
                    if let Some(cell) = buffers[parity].get(base.saturating_add(index)) {
                        cell.store(*word, Ordering::Release);
                    }
                }
            };
            let masks = thread::scope(|scope| {
                let mut handles = Vec::with_capacity(workers);
                for (worker, state) in self.states.chunks_mut(1).enumerate() {
                    let read = &read;
                    let write = &write;
                    handles.push(scope.spawn(move || {
                        let Some(local) = state.first_mut() else {
                            return BitPlane256::default();
                        };
                        let incoming = read(worker.saturating_add(1) % workers);
                        let weight = u8::try_from(worker % 3).unwrap_or(0);
                        local.weighted_saturating_add(1_u8.saturating_add(weight), seed);
                        local.combine_saturating(incoming);
                        let mask = BitPlane256 {
                            words: [
                                local.words[0] & incoming.words[0],
                                local.words[1] | incoming.words[1],
                                local.words[2] ^ incoming.words[2],
                                local.words[3] & !incoming.words[3],
                            ],
                        };
                        phase1.wait(phase1_expected, workers);
                        write(worker, mask);
                        phase2.wait(phase2_expected, workers);
                        if worker == 0 {
                            flushed.fetch_add(1, Ordering::Release);
                        }
                        mask
                    }));
                }
                handles
                    .into_iter()
                    .filter_map(|handle| handle.join().ok())
                    .collect::<Vec<_>>()
            });
            for (worker, mask) in masks.iter().enumerate() {
                if mask.words.iter().any(|word| *word != 0) {
                    self.active.set(worker);
                } else {
                    self.active.clear(worker);
                }
            }
            self.generation.fetch_add(1, Ordering::Release);
        }
    }
}

impl Default for BspScheduler {
    fn default() -> Self {
        Self::new()
    }
}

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
