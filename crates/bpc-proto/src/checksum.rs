const CRC32C_POLYNOMIAL: u32 = 0x82F6_3B78;
const FNV1A32_OFFSET: u32 = 0x811C_9DC5;
const FNV1A32_PRIME: u32 = 0x0100_0193;
const FNV1A64_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const FNV1A64_PRIME: u64 = 0x0000_0100_0000_01B3;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChecksumKind {
    Crc32c,
    Fnv1a32,
    Fnv1a64,
    Internet,
}

impl ChecksumKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Crc32c => "crc32c",
            Self::Fnv1a32 => "fnv1a32",
            Self::Fnv1a64 => "fnv1a64",
            Self::Internet => "internet",
        }
    }

    pub const fn hex_digits(self) -> usize {
        match self {
            Self::Internet => 4,
            Self::Fnv1a64 => 16,
            Self::Crc32c | Self::Fnv1a32 => 8,
        }
    }

    pub fn compute(self, bytes: &[u8]) -> u64 {
        match self {
            Self::Crc32c => u64::from(crc32c(bytes)),
            Self::Fnv1a32 => u64::from(fnv1a32(bytes)),
            Self::Fnv1a64 => fnv1a64(bytes),
            Self::Internet => u64::from(internet_checksum(bytes)),
        }
    }

    pub fn matches(self, bytes: &[u8], expected: u64) -> bool {
        self.compute(bytes) == expected
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Crc32c {
    state: u32,
}

impl Crc32c {
    pub const fn new() -> Self {
        Self { state: u32::MAX }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.state ^= u32::from(byte);
            for _ in 0..8 {
                let mask = 0_u32.wrapping_sub(self.state & 1);
                self.state = (self.state >> 1) ^ (CRC32C_POLYNOMIAL & mask);
            }
        }
    }

    pub const fn finish(self) -> u32 {
        !self.state
    }
}

impl Default for Crc32c {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fnv1a32 {
    state: u32,
}

impl Fnv1a32 {
    pub const fn new() -> Self {
        Self {
            state: FNV1A32_OFFSET,
        }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.state ^= u32::from(byte);
            self.state = self.state.wrapping_mul(FNV1A32_PRIME);
        }
    }

    pub const fn finish(self) -> u32 {
        self.state
    }
}

impl Default for Fnv1a32 {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Fnv1a64 {
    state: u64,
}

impl Fnv1a64 {
    pub const fn new() -> Self {
        Self {
            state: FNV1A64_OFFSET,
        }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.state ^= u64::from(byte);
            self.state = self.state.wrapping_mul(FNV1A64_PRIME);
        }
    }

    pub const fn finish(self) -> u64 {
        self.state
    }
}

impl Default for Fnv1a64 {
    fn default() -> Self {
        Self::new()
    }
}

pub fn crc32c(bytes: &[u8]) -> u32 {
    let mut checksum = Crc32c::new();
    checksum.update(bytes);
    checksum.finish()
}

pub fn fnv1a32(bytes: &[u8]) -> u32 {
    let mut checksum = Fnv1a32::new();
    checksum.update(bytes);
    checksum.finish()
}

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut checksum = Fnv1a64::new();
    checksum.update(bytes);
    checksum.finish()
}

pub fn internet_checksum(bytes: &[u8]) -> u16 {
    let mut sum = 0_u32;
    let (chunks, remainder) = bytes.as_chunks::<2>();
    for &[high, low] in chunks {
        sum = sum.wrapping_add((u32::from(high) << 8) | u32::from(low));
    }
    if let Some(&last) = remainder.first() {
        sum = sum.wrapping_add(u32::from(last) << 8);
    }
    while sum > u32::from(u16::MAX) {
        let fold = sum & u32::from(u16::MAX);
        sum = fold + (sum >> 16);
    }
    !u16::try_from(sum).unwrap_or(0)
}
