fn main() {
    const N: usize = 512;
    let mut a = vec![0i64; N * N];
    let mut b = vec![0i64; N * N];
    let mut c = vec![0i64; N * N];

    for i in 0..N * N {
        a[i] = (i % 7) as i64;
        b[i] = (i % 5) as i64;
    }

    for i in 0..N {
        for k in 0..N {
            for j in 0..N {
                c[i * N + j] += a[i * N + k] * b[k * N + j];
            }
        }
    }

    let mut checksum: i64 = 0;
    for value in &c {
        checksum += *value;
    }
    println!("{}", checksum);
}
