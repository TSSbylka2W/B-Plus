use std::hint::black_box;

fn main() {
    let mut args = std::env::args().skip(1);
    let limit: i64 = args
        .next()
        .and_then(|text| text.parse().ok())
        .unwrap_or(200_000_000);
    let limit = black_box(limit);
    let mut acc: i64 = 0;
    let mut i: i64 = 1;
    while i <= limit {
        acc = acc.wrapping_add(i % 1_000_007);
        i += 1;
    }
    println!("{}", black_box(acc));
}
