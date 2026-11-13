fn main() {
    let n = 4000usize;
    let mut xs = vec![0i64; n];

    let mut seed: i64 = 12345;
    for i in 0..n {
        seed = (seed.wrapping_mul(1103515245).wrapping_add(12345)) % 2147483648;
        xs[i] = seed % 100000;
    }

    for i in 1..n {
        let value = xs[i];
        let mut j = i as isize - 1;
        while j >= 0 && xs[j as usize] > value {
            xs[(j + 1) as usize] = xs[j as usize];
            j -= 1;
        }
        xs[(j + 1) as usize] = value;
    }

    let mut checksum: i64 = 0;
    for &x in &xs {
        checksum = (checksum * 31 + x) % 1000000007;
    }
    println!("{}", checksum);
}
