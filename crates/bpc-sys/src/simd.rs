const CRC32C_POLYNOMIAL: u32 = 0x82F6_3B78;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuFeatures {
    pub sse2: bool,
    pub avx2: bool,
    pub sse42: bool,
}

pub fn cpu_features() -> CpuFeatures {
    #[cfg(target_arch = "x86_64")]
    {
        CpuFeatures {
            sse2: std::arch::is_x86_feature_detected!("sse2"),
            avx2: std::arch::is_x86_feature_detected!("avx2"),
            sse42: std::arch::is_x86_feature_detected!("sse4.2"),
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        CpuFeatures {
            sse2: false,
            avx2: false,
            sse42: false,
        }
    }
}

pub fn internet_checksum(bytes: &[u8]) -> u16 {
    fold_checksum(internet_sum(bytes))
}

pub fn internet_checksum_scalar(bytes: &[u8]) -> u16 {
    fold_checksum(internet_sum_scalar(bytes))
}

pub fn fold_checksum(sum: u32) -> u16 {
    !u16::try_from(fold32(sum)).unwrap_or(0)
}

pub fn internet_sum(bytes: &[u8]) -> u32 {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: the CPU reports AVX2 support and byte length is respected.
            return unsafe { internet_sum_avx2(bytes) };
        }
        if std::arch::is_x86_feature_detected!("sse2") {
            // SAFETY: the CPU reports SSE2 support and byte length is respected.
            return unsafe { internet_sum_sse2(bytes) };
        }
    }
    internet_sum_scalar(bytes)
}

pub fn internet_sum_scalar(bytes: &[u8]) -> u32 {
    fold32(scalar_sum(bytes))
}

fn scalar_sum(bytes: &[u8]) -> u32 {
    let mut sum = 0_u32;
    let (chunks, remainder) = bytes.as_chunks::<2>();
    for &[high, low] in chunks {
        sum = sum.wrapping_add((u32::from(high) << 8) | u32::from(low));
    }
    if let Some(&last) = remainder.first() {
        sum = sum.wrapping_add(u32::from(last) << 8);
    }
    sum
}

fn fold32(mut sum: u32) -> u32 {
    while sum > u32::from(u16::MAX) {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    sum
}

#[cfg(target_arch = "x86_64")]
fn fold_wide(mut value: u64) -> u32 {
    let mask = u64::from(u32::MAX);
    while value > mask {
        value = (value & mask) + (value >> 32);
    }
    fold32(u32::try_from(value).unwrap_or(u32::MAX))
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse2")]
unsafe fn internet_sum_sse2(bytes: &[u8]) -> u32 {
    use std::arch::x86_64::{
        _mm_add_epi64, _mm_and_si128, _mm_loadu_si128, _mm_sad_epu8, _mm_set1_epi16,
        _mm_setzero_si128, _mm_slli_epi64, _mm_storeu_si128,
    };
    // SAFETY: the caller guarantees SSE2 support; chunk slices are valid for 16-byte loads.
    unsafe {
        let (chunks, tail) = bytes.as_chunks::<16>();
        let zero = _mm_setzero_si128();
        let even_mask = _mm_set1_epi16(0x00FF);
        let odd_mask = _mm_set1_epi16(-256);
        let mut acc = _mm_setzero_si128();
        for chunk in chunks {
            let value = _mm_loadu_si128(chunk.as_ptr().cast());
            let even = _mm_sad_epu8(_mm_and_si128(value, even_mask), zero);
            let odd = _mm_sad_epu8(_mm_and_si128(value, odd_mask), zero);
            acc = _mm_add_epi64(acc, _mm_slli_epi64(even, 8));
            acc = _mm_add_epi64(acc, odd);
        }
        let mut lanes = [0_u64; 2];
        _mm_storeu_si128(lanes.as_mut_ptr().cast(), acc);
        let tail = u64::from(scalar_sum(tail));
        fold_wide(lanes[0].wrapping_add(lanes[1]).wrapping_add(tail))
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn internet_sum_avx2(bytes: &[u8]) -> u32 {
    use std::arch::x86_64::{
        _mm256_add_epi64, _mm256_and_si256, _mm256_loadu_si256, _mm256_sad_epu8, _mm256_set1_epi16,
        _mm256_setzero_si256, _mm256_slli_epi64, _mm256_storeu_si256,
    };
    // SAFETY: the caller guarantees AVX2 support; chunk slices are valid for 32-byte loads.
    unsafe {
        let (chunks, tail) = bytes.as_chunks::<32>();
        let zero = _mm256_setzero_si256();
        let even_mask = _mm256_set1_epi16(0x00FF);
        let odd_mask = _mm256_set1_epi16(-256);
        let mut acc = _mm256_setzero_si256();
        for chunk in chunks {
            let value = _mm256_loadu_si256(chunk.as_ptr().cast());
            let even = _mm256_sad_epu8(_mm256_and_si256(value, even_mask), zero);
            let odd = _mm256_sad_epu8(_mm256_and_si256(value, odd_mask), zero);
            acc = _mm256_add_epi64(acc, _mm256_slli_epi64(even, 8));
            acc = _mm256_add_epi64(acc, odd);
        }
        let mut lanes = [0_u64; 4];
        _mm256_storeu_si256(lanes.as_mut_ptr().cast(), acc);
        let mut total = u64::from(scalar_sum(tail));
        for lane in lanes {
            total = total.wrapping_add(lane);
        }
        fold_wide(total)
    }
}

pub fn crc32c(bytes: &[u8]) -> u32 {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("sse4.2") {
            // SAFETY: the CPU reports SSE4.2 support and byte length is respected.
            return unsafe { crc32c_sse42(bytes) };
        }
    }
    crc32c_scalar(bytes)
}

pub fn crc32c_scalar(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = 0_u32.wrapping_sub(crc & 1);
            crc = (crc >> 1) ^ (CRC32C_POLYNOMIAL & mask);
        }
    }
    !crc
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse4.2")]
unsafe fn crc32c_sse42(bytes: &[u8]) -> u32 {
    use std::arch::x86_64::{_mm_crc32_u8, _mm_crc32_u64};
    // SAFETY: the caller guarantees SSE4.2 support; chunk slices are valid for 8-byte reads.
    unsafe {
        let (chunks, remainder) = bytes.as_chunks::<8>();
        let mut crc = u64::from(u32::MAX);
        for chunk in chunks {
            let value = std::ptr::read_unaligned(chunk.as_ptr().cast::<u64>());
            crc = _mm_crc32_u64(crc, value);
        }
        let mut tail = u32::try_from(crc & u64::from(u32::MAX)).unwrap_or(0);
        for &byte in remainder {
            tail = _mm_crc32_u8(tail, byte);
        }
        !tail
    }
}
