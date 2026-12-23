#[cfg(target_arch = "x86_64")]
unsafe fn load_u8x16(bytes: &[u8; 16]) -> std::arch::x86_64::__m128i {
    unsafe { std::mem::transmute_copy::<[u8; 16], std::arch::x86_64::__m128i>(bytes) }
}

#[cfg(target_arch = "x86_64")]
unsafe fn load_u8x32(bytes: &[u8; 32]) -> std::arch::x86_64::__m256i {
    unsafe { std::mem::transmute_copy::<[u8; 32], std::arch::x86_64::__m256i>(bytes) }
}

pub fn pack_u4(lanes: &[u8; 32]) -> [u8; 16] {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            return unsafe { pack_avx2(lanes) };
        }
    }
    pack_scalar(lanes)
}

pub fn unpack_u4(bytes: &[u8; 16]) -> [u8; 32] {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            return unsafe { unpack_avx2(bytes) };
        }
    }
    unpack_scalar(bytes)
}

pub fn sat_add_u4(bytes: &mut [u8; 16], delta: u8) {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            *bytes = unsafe { sat_add_avx2(bytes, delta) };
            return;
        }
    }
    sat_add_scalar(bytes, delta);
}

pub fn sat_sub_u4(bytes: &mut [u8; 16], delta: u8) {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            *bytes = unsafe { sat_sub_avx2(bytes, delta) };
            return;
        }
    }
    sat_sub_scalar(bytes, delta);
}

pub fn pack_scalar(lanes: &[u8; 32]) -> [u8; 16] {
    let mut bytes = [0_u8; 16];
    let (pairs, _) = lanes.as_chunks::<2>();
    for (index, pair) in pairs.iter().enumerate() {
        let [low, high] = *pair;
        bytes[index] = (low & 0x0F) | ((high & 0x0F) << 4);
    }
    bytes
}

pub fn unpack_scalar(bytes: &[u8; 16]) -> [u8; 32] {
    let mut lanes = [0_u8; 32];
    for (index, byte) in bytes.iter().enumerate() {
        lanes[index * 2] = byte & 0x0F;
        lanes[index * 2 + 1] = (byte >> 4) & 0x0F;
    }
    lanes
}

pub fn sat_add_scalar(bytes: &mut [u8; 16], delta: u8) {
    let add = delta.min(15);
    for byte in bytes {
        let low = (*byte & 0x0F).saturating_add(add).min(15);
        let high = ((*byte >> 4) & 0x0F).saturating_add(add).min(15);
        *byte = low | (high << 4);
    }
}

pub fn sat_sub_scalar(bytes: &mut [u8; 16], delta: u8) {
    let sub = delta.min(15);
    for byte in bytes {
        let low = (*byte & 0x0F).saturating_sub(sub);
        let high = ((*byte >> 4) & 0x0F).saturating_sub(sub);
        *byte = low | (high << 4);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn pack_avx2(lanes: &[u8; 32]) -> [u8; 16] {
    use std::arch::x86_64::{
        _mm_cvtsi128_si64, _mm256_and_si256, _mm256_castsi256_si128, _mm256_extracti128_si256,
        _mm256_maddubs_epi16, _mm256_set1_epi8, _mm256_set1_epi16, _mm256_setr_epi8,
        _mm256_shuffle_epi8,
    };
    unsafe {
        let input = load_u8x32(lanes);
        let masked = _mm256_and_si256(input, _mm256_set1_epi8(0x0F));
        let weights = _mm256_set1_epi16(0x1001);
        let words = _mm256_maddubs_epi16(masked, weights);
        let gather = _mm256_setr_epi8(
            0, 2, 4, 6, 8, 10, 12, 14, -128, -128, -128, -128, -128, -128, -128, -128, 0, 2, 4, 6,
            8, 10, 12, 14, -128, -128, -128, -128, -128, -128, -128, -128,
        );
        let packed = _mm256_shuffle_epi8(words, gather);
        let low = _mm_cvtsi128_si64(_mm256_castsi256_si128(packed));
        let high = _mm_cvtsi128_si64(_mm256_extracti128_si256(packed, 1));
        let mut out = [0_u8; 16];
        out[..8].copy_from_slice(&low.to_ne_bytes());
        out[8..].copy_from_slice(&high.to_ne_bytes());
        out
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn unpack_avx2(bytes: &[u8; 16]) -> [u8; 32] {
    use std::arch::x86_64::_mm256_broadcastsi128_si256;
    unsafe {
        let input = load_u8x16(bytes);
        let wide = _mm256_broadcastsi128_si256(input);
        let lanes = unpack_vec(wide);
        let mut out = [0_u8; 32];
        std::arch::x86_64::_mm256_storeu_si256(out.as_mut_ptr().cast(), lanes);
        out
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn unpack_vec(input: std::arch::x86_64::__m256i) -> std::arch::x86_64::__m256i {
    use std::arch::x86_64::{
        _mm256_and_si256, _mm256_blendv_epi8, _mm256_set1_epi8, _mm256_set1_epi16,
        _mm256_setr_epi8, _mm256_shuffle_epi8, _mm256_srli_epi16,
    };
    let duplicate = _mm256_setr_epi8(
        0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
        14, 14, 15, 15,
    );
    let dup = _mm256_shuffle_epi8(input, duplicate);
    let low = _mm256_and_si256(dup, _mm256_set1_epi8(0x0F));
    let high = _mm256_and_si256(_mm256_srli_epi16(dup, 4), _mm256_set1_epi8(0x0F));
    let odd = _mm256_set1_epi16(-256_i16);
    _mm256_blendv_epi8(low, high, odd)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn pack_vec(lanes: std::arch::x86_64::__m256i) -> std::arch::x86_64::__m256i {
    use std::arch::x86_64::{
        _mm256_and_si256, _mm256_maddubs_epi16, _mm256_set1_epi8, _mm256_set1_epi16,
        _mm256_setr_epi8, _mm256_shuffle_epi8,
    };
    let masked = _mm256_and_si256(lanes, _mm256_set1_epi8(0x0F));
    let words = _mm256_maddubs_epi16(masked, _mm256_set1_epi16(0x1001));
    let gather = _mm256_setr_epi8(
        0, 2, 4, 6, 8, 10, 12, 14, -128, -128, -128, -128, -128, -128, -128, -128, 0, 2, 4, 6, 8,
        10, 12, 14, -128, -128, -128, -128, -128, -128, -128, -128,
    );
    _mm256_shuffle_epi8(words, gather)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn store_packed(packed: std::arch::x86_64::__m256i) -> [u8; 16] {
    use std::arch::x86_64::{_mm_cvtsi128_si64, _mm256_castsi256_si128, _mm256_extracti128_si256};
    let low = _mm_cvtsi128_si64(_mm256_castsi256_si128(packed));
    let high = _mm_cvtsi128_si64(_mm256_extracti128_si256(packed, 1));
    let mut out = [0_u8; 16];
    out[..8].copy_from_slice(&low.to_ne_bytes());
    out[8..].copy_from_slice(&high.to_ne_bytes());
    out
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn sat_add_avx2(bytes: &[u8; 16], delta: u8) -> [u8; 16] {
    use std::arch::x86_64::{
        _mm256_adds_epi8, _mm256_and_si256, _mm256_broadcastsi128_si256, _mm256_set1_epi8,
        _mm256_slli_epi16, _mm256_srli_epi16,
    };
    unsafe {
        let input = load_u8x16(bytes);
        let lanes = unpack_vec(_mm256_broadcastsi128_si256(input));
        let scaled = _mm256_slli_epi16(lanes, 3);
        let increment = i8::try_from(delta.min(15) * 8).unwrap_or(0);
        let added = _mm256_adds_epi8(scaled, _mm256_set1_epi8(increment));
        let masked = _mm256_and_si256(added, _mm256_set1_epi8(-8));
        let back = _mm256_srli_epi16(masked, 3);
        store_packed(pack_vec(back))
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn sat_sub_avx2(bytes: &[u8; 16], delta: u8) -> [u8; 16] {
    use std::arch::x86_64::{
        _mm256_broadcastsi128_si256, _mm256_set1_epi8, _mm256_slli_epi16, _mm256_srli_epi16,
        _mm256_subs_epu8,
    };
    unsafe {
        let input = load_u8x16(bytes);
        let lanes = unpack_vec(_mm256_broadcastsi128_si256(input));
        let scaled = _mm256_slli_epi16(lanes, 3);
        let decrement = i8::try_from(delta.min(15) * 8).unwrap_or(0);
        let subtracted = _mm256_subs_epu8(scaled, _mm256_set1_epi8(decrement));
        let back = _mm256_srli_epi16(subtracted, 3);
        store_packed(pack_vec(back))
    }
}

#[cfg(test)]
mod tests {
    use super::{pack_u4, sat_add_u4, sat_sub_u4, unpack_u4};

    fn lanes() -> [u8; 32] {
        let mut values = [0_u8; 32];
        for (index, value) in values.iter_mut().enumerate() {
            *value = u8::try_from((index * 7 + 3) % 16).unwrap_or(0);
        }
        values
    }

    #[test]
    fn pack_and_unpack_roundtrip() {
        let values = lanes();
        let packed = pack_u4(&values);
        assert_eq!(unpack_u4(&packed), values);
        assert_eq!(super::unpack_scalar(&super::pack_scalar(&values)), values);
    }

    #[test]
    fn saturating_arithmetic_matches_scalar() {
        let packed = pack_u4(&lanes());
        for delta in 0..=20_u8 {
            let mut avx_add = packed;
            sat_add_u4(&mut avx_add, delta);
            let mut scalar_add = packed;
            super::sat_add_scalar(&mut scalar_add, delta);
            assert_eq!(avx_add, scalar_add);
            let mut avx_sub = packed;
            sat_sub_u4(&mut avx_sub, delta);
            let mut scalar_sub = packed;
            super::sat_sub_scalar(&mut scalar_sub, delta);
            assert_eq!(avx_sub, scalar_sub);
        }
    }
}
