fn main() {
    let mut best = 0u32;
    for n in 1u64..1_000_000 {
        let mut x = n;
        let mut len = 1u32;
        while x != 1 {
            if x % 2 == 0 {
                x /= 2;
            } else {
                x = 3 * x + 1;
            }
            len += 1;
        }
        if len > best { best = len; }
    }
    println!("{}", best);
}
