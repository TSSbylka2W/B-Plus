use std::hint::black_box;

fn next_random(mut x: u64) -> u64 {
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

fn main() {
    let mut args = std::env::args().skip(1);
    let seed: u64 = args
        .next()
        .and_then(|text| text.parse().ok())
        .unwrap_or(12345);
    let n: u64 = args
        .next()
        .and_then(|text| text.parse().ok())
        .unwrap_or(200_000_000);
    let seed = black_box(seed);
    let n = black_box(n);
    let mut state = seed;
    let mut acc: u64 = 1;
    let mut i: u64 = 0;
    while i < n {
        state = next_random(state);
        let sample = state % 1_000_000;
        if (sample & 1) == 0 {
            acc = acc.wrapping_mul(3).wrapping_add(sample);
        } else {
            acc ^= (sample << 5) | (sample >> 59);
        }
        i += 1;
    }
    println!("{}", black_box(acc as i64));
}
