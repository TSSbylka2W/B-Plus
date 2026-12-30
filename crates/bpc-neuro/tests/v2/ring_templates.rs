pub const REFERENCE_RING: &str = r"use std::sync::atomic::{AtomicU64, Ordering};

#[repr(C, align(64))]
pub struct __RING__ {
    head: AtomicU64,
    _pad0: [u8; 56],
    tail: AtomicU64,
    cap: usize,
    _pad1: [u8; 48],
    slots: [AtomicU64; 64],
}

impl __RING__ {
    pub fn new(cap: usize) -> Self {
        Self {
            head: AtomicU64::new(0),
            _pad0: [0; 56],
            tail: AtomicU64::new(0),
            cap: cap.min(64),
            _pad1: [0; 48],
            slots: [const { AtomicU64::new(0) }; 64],
        }
    }

    pub fn push(&self, value: u64) -> bool {
        let limit = self.cap.min(64) as u64;
        if limit == 0 {
            return false;
        }
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= limit {
            return false;
        }
        let index = (tail & 63) as usize;
        let slot = match self.slots.get(index) {
            Some(value) => value,
            None => return false,
        };
        slot.store(value, Ordering::Relaxed);
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        true
    }

    pub fn pop(&self) -> Option<u64> {
        if self.cap == 0 {
            return None;
        }
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        let index = (head & 63) as usize;
        let value = self.slots.get(index)?.load(Ordering::Relaxed);
        self.head.store(head.wrapping_add(1), Ordering::Release);
        Some(value)
    }
}

fn ring_mix(hash: &mut u64, value: u64) {
    *hash = (*hash ^ value).wrapping_mul(0x100000001b3);
}

pub fn __FN__(capacity: u32, ops: &[u64]) -> u64 {
    let ring = __RING__::new(capacity as usize);
    let mut hash = 0xcbf29ce484222325u64;
    let mut index = 0usize;
    while index < ops.len() {
        let raw = match ops.get(index) {
            Some(value) => *value,
            None => break,
        };
        if raw & (1u64 << 63) == 0 {
            let ok = ring.push(raw);
            ring_mix(&mut hash, if ok { 1 } else { 0 });
        } else {
            match ring.pop() {
                Some(value) => ring_mix(&mut hash, value),
                None => ring_mix(&mut hash, u64::MAX),
            }
        }
        index += 1;
    }
    hash
}
";
