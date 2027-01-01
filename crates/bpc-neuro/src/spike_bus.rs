use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

pub const RING_CAPACITY: usize = 64;
const EMPTY: u64 = u64::MAX;

pub const KIND_SENSORY: u16 = 1;
pub const KIND_DMN: u16 = 2;
pub const KIND_PARLIAMENT: u16 = 3;
pub const KIND_GEODESIC: u16 = 4;
pub const KIND_PREDICTOR: u16 = 5;
pub const KIND_HOMEOSTASIS: u16 = 6;
pub const KIND_META: u16 = 7;
pub const KIND_RESONANCE: u16 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spike {
    pub kind: u16,
    pub magnitude: f32,
}

pub fn pack_spike(spike: Spike) -> u64 {
    let kind = u64::from(spike.kind);
    let magnitude = u64::from(spike.magnitude.max(0.0).to_bits());
    (kind << 32) | magnitude
}

pub fn unpack_spike(bits: u64) -> Spike {
    let kind = u16::try_from((bits >> 32) & u64::from(u16::MAX)).unwrap_or(0);
    let magnitude = u32::try_from(bits & u64::from(u32::MAX)).map_or(0.0, f32::from_bits);
    Spike { kind, magnitude }
}

pub struct SpscRing {
    slots: Vec<AtomicU64>,
    write: AtomicUsize,
    read: AtomicUsize,
    dropped: AtomicU64,
    mask: usize,
}

impl SpscRing {
    pub fn new() -> Self {
        let slots = (0..RING_CAPACITY).map(|_| AtomicU64::new(EMPTY)).collect();
        Self {
            slots,
            write: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
            dropped: AtomicU64::new(0),
            mask: RING_CAPACITY.saturating_sub(1),
        }
    }

    pub fn try_push(&self, bits: u64) -> bool {
        let writable = bits != EMPTY;
        let current = self.write.load(Ordering::Relaxed);
        let index = current & self.mask;
        let Some(slot) = self.slots.get(index) else {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return false;
        };
        if !writable || slot.load(Ordering::Relaxed) != EMPTY {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        slot.store(bits, Ordering::Release);
        self.write.store(current.wrapping_add(1), Ordering::Release);
        true
    }

    pub fn try_pop(&self) -> Option<u64> {
        let current = self.read.load(Ordering::Relaxed);
        let index = current & self.mask;
        let slot = self.slots.get(index)?;
        let bits = slot.load(Ordering::Acquire);
        if bits == EMPTY {
            return None;
        }
        slot.store(EMPTY, Ordering::Relaxed);
        self.read.store(current.wrapping_add(1), Ordering::Release);
        Some(bits)
    }

    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn len(&self) -> usize {
        let write = self.write.load(Ordering::Acquire);
        let read = self.read.load(Ordering::Acquire);
        write.wrapping_sub(read).min(RING_CAPACITY)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for SpscRing {
    fn default() -> Self {
        Self::new()
    }
}

pub struct SpikeBus {
    count: usize,
    rings: Vec<SpscRing>,
}

impl SpikeBus {
    pub fn new(circuits: usize) -> Self {
        let count = circuits.max(1);
        let rings = (0..count.saturating_mul(count))
            .map(|_| SpscRing::new())
            .collect();
        Self { count, rings }
    }

    fn ring(&self, source: usize, dest: usize) -> Option<&SpscRing> {
        if source >= self.count || dest >= self.count || source == dest {
            return None;
        }
        self.rings
            .get(source.saturating_mul(self.count).saturating_add(dest))
    }

    pub fn send(&self, source: usize, dest: usize, spike: Spike) -> bool {
        self.ring(source, dest)
            .is_some_and(|ring| ring.try_push(pack_spike(spike)))
    }

    pub fn broadcast(&self, source: usize, spike: Spike) -> usize {
        let mut delivered = 0_usize;
        for dest in 0..self.count {
            if dest != source && self.send(source, dest, spike) {
                delivered = delivered.saturating_add(1);
            }
        }
        delivered
    }

    pub fn drain(&self, dest: usize) -> Vec<Spike> {
        let mut out = Vec::new();
        for source in 0..self.count {
            if source == dest {
                continue;
            }
            let Some(ring) = self.ring(source, dest) else {
                continue;
            };
            while let Some(bits) = ring.try_pop() {
                out.push(unpack_spike(bits));
            }
        }
        out
    }

    pub fn dropped(&self) -> u64 {
        self.rings
            .iter()
            .fold(0_u64, |total, ring| total.saturating_add(ring.dropped()))
    }

    pub fn count(&self) -> usize {
        self.count
    }
}

#[cfg(test)]
#[path = "spike_bus_tests.rs"]
mod tests;
