fn main() {
    const N: usize = 64;
    let mut a = [[0i64; N]; N];
    let mut b = [[0i64; N]; N];
    let mut c = [[0i64; N]; N];

    for i in 0..N * N {
        a[i / N][i % N] = (i % 7) as i64;
        b[i / N][i % N] = (i % 5) as i64;
    }

    for i in 0..N {
        for k in 0..N {
            for j in 0..N {
                c[i][j] += a[i][k] * b[k][j];
            }
        }
    }

    let mut checksum: i64 = 0;
    for i in 0..N {
        for j in 0..N {
            checksum += c[i][j];
        }
    }
    println!("{}", checksum);
}
