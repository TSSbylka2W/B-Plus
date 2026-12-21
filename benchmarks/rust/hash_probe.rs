fn main() {
    let n: usize = 1_048_576;
    let mut data = vec![0_i64; n];
    for (i, slot) in data.iter_mut().enumerate() {
        *slot = (i as i64) * 3 + ((i as i64) & 7);
    }
    let mut acc: i64 = 0;
    let mut q: i64 = 0;
    while q < 250_000 {
        let target: i64 = (q * 7919) % ((n as i64) * 3);
        let mut lo: i64 = 0;
        let mut hi: i64 = (n as i64) - 1;
        let mut found: i64 = -1;
        while lo <= hi {
            let mid = lo + ((hi - lo) >> 1);
            let value = data[mid as usize];
            if value == target {
                found = mid;
                lo = n as i64;
            } else if value < target {
                lo = mid + 1;
            } else {
                hi = mid - 1;
            }
        }
        acc += found;
        q += 1;
    }
    println!("{}", acc);
}
