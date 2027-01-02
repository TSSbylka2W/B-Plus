use std::hint::black_box;

fn main() {
    let mut args = std::env::args().skip(1);
    let bytes: usize = args
        .next()
        .and_then(|text| text.parse().ok())
        .unwrap_or(1_048_576);
    let passes: u64 = args
        .next()
        .and_then(|text| text.parse().ok())
        .unwrap_or(200);
    let bytes = black_box(bytes);
    let passes = black_box(passes);
    let mut buf = vec![b'a'; bytes];
    buf[bytes - 8] = b'Z';
    let buf = black_box(&buf);
    let mut count: u64 = 0;
    let mut pass: u64 = 0;
    while pass < passes {
        let mut index: usize = 0;
        while index < bytes {
            if buf[index] == b'Z' {
                count += 1;
            }
            index += 1;
        }
        pass += 1;
    }
    println!("{}", black_box(count));
}
