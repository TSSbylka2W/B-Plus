const ROUND_CONSTANTS: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

const INITIAL_STATE: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

pub fn digest(bytes: &[u8]) -> [u8; 32] {
    let mut state = INITIAL_STATE;
    let mut message = Vec::with_capacity(bytes.len().saturating_add(72));
    message.extend_from_slice(bytes);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    let bit_length = u64::try_from(bytes.len())
        .unwrap_or(u64::MAX)
        .wrapping_mul(8);
    message.extend_from_slice(&bit_length.to_be_bytes());
    for chunk in message.as_chunks::<64>().0 {
        compress(&mut state, chunk);
    }
    let mut output = [0_u8; 32];
    for (slot, value) in output.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *slot = value.to_be_bytes();
    }
    output
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut output = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn compress(state: &mut [u32; 8], chunk: &[u8]) {
    let mut schedule = [0_u32; 64];
    for (index, word) in chunk.as_chunks::<4>().0.iter().take(16).enumerate() {
        let value = u32::from_be_bytes(*word);
        if let Some(slot) = schedule.get_mut(index) {
            *slot = value;
        }
    }
    for index in 16_usize..64 {
        let previous_two = word_at(&schedule, index.saturating_sub(2));
        let previous_fifteen = word_at(&schedule, index.saturating_sub(15));
        let combined = small_sigma1(previous_two)
            .wrapping_add(word_at(&schedule, index.saturating_sub(7)))
            .wrapping_add(small_sigma0(previous_fifteen))
            .wrapping_add(word_at(&schedule, index.saturating_sub(16)));
        if let Some(slot) = schedule.get_mut(index) {
            *slot = combined;
        }
    }
    let [
        mut first,
        mut second,
        mut third,
        mut fourth,
        mut fifth,
        mut sixth,
        mut seventh,
        mut eighth,
    ] = *state;
    for (round, constant) in ROUND_CONSTANTS.iter().enumerate() {
        let upper = eighth
            .wrapping_add(big_sigma1(fifth))
            .wrapping_add(choose(fifth, sixth, seventh))
            .wrapping_add(*constant)
            .wrapping_add(word_at(&schedule, round));
        let lower = big_sigma0(first).wrapping_add(majority(first, second, third));
        eighth = seventh;
        seventh = sixth;
        sixth = fifth;
        fifth = fourth.wrapping_add(upper);
        fourth = third;
        third = second;
        second = first;
        first = upper.wrapping_add(lower);
    }
    let [
        initial_first,
        initial_second,
        initial_third,
        initial_fourth,
        initial_fifth,
        initial_sixth,
        initial_seventh,
        initial_eighth,
    ] = *state;
    *state = [
        initial_first.wrapping_add(first),
        initial_second.wrapping_add(second),
        initial_third.wrapping_add(third),
        initial_fourth.wrapping_add(fourth),
        initial_fifth.wrapping_add(fifth),
        initial_sixth.wrapping_add(sixth),
        initial_seventh.wrapping_add(seventh),
        initial_eighth.wrapping_add(eighth),
    ];
}

fn word_at(words: &[u32; 64], index: usize) -> u32 {
    words.get(index).copied().unwrap_or(0)
}

fn choose(x: u32, y: u32, z: u32) -> u32 {
    (x & y) ^ (!x & z)
}

fn majority(x: u32, y: u32, z: u32) -> u32 {
    (x & y) ^ (x & z) ^ (y & z)
}

fn big_sigma0(value: u32) -> u32 {
    value.rotate_right(2) ^ value.rotate_right(13) ^ value.rotate_right(22)
}

fn big_sigma1(value: u32) -> u32 {
    value.rotate_right(6) ^ value.rotate_right(11) ^ value.rotate_right(25)
}

fn small_sigma0(value: u32) -> u32 {
    value.rotate_right(7) ^ value.rotate_right(18) ^ (value >> 3)
}

fn small_sigma1(value: u32) -> u32 {
    value.rotate_right(17) ^ value.rotate_right(19) ^ (value >> 10)
}
