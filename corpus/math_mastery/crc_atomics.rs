use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

pub fn crc32_table_entry(byte: u8) -> u32 {
    let mut value = u32::from(byte);
    for _ in 0..8 {
        let mask = 0_u32.wrapping_sub(value & 1);
        value = (value >> 1) ^ (0xedb8_8320 & mask);
    }
    value
}

pub fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &byte in data {
        let index = usize::from((crc as u8) ^ byte);
        crc = (crc >> 8) ^ crc32_table_entry(u8::try_from(index).unwrap_or(0));
    }
    crc
}

pub fn gf256_xtime(value: u8) -> u8 {
    let shifted = value << 1;
    if value & 0x80 != 0 {
        shifted ^ 0x1b
    } else {
        shifted
    }
}

pub fn gf256_mul(mut left: u8, mut right: u8) -> u8 {
    let mut product = 0_u8;
    for _ in 0..8 {
        if right & 1 != 0 {
            product ^= left;
        }
        left = gf256_xtime(left);
        right >>= 1;
    }
    product
}

pub struct ReleaseSlot {
    sequence: AtomicU64,
    value: AtomicU64,
}

impl ReleaseSlot {
    pub fn new() -> Self {
        Self { sequence: AtomicU64::new(0), value: AtomicU64::new(0) }
    }

    pub fn publish(&self, value: u64) {
        let next = self.sequence.load(Ordering::Relaxed).wrapping_add(1);
        self.value.store(value, Ordering::Relaxed);
        self.sequence.store(next, Ordering::Release);
    }

    pub fn read(&self) -> Option<u64> {
        let before = self.sequence.load(Ordering::Acquire);
        if before == 0 {
            return None;
        }
        let value = self.value.load(Ordering::Relaxed);
        let after = self.sequence.load(Ordering::Acquire);
        (before == after).then_some(value)
    }
}

pub fn increment_counter(counter: &AtomicUsize) -> usize {
    counter.fetch_add(1, Ordering::AcqRel)
}
