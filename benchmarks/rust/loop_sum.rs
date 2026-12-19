fn main() {
    let n: i64 = 20_000_000;
    let mut sum: i64 = 0;
    let mut i: i64 = 1;
    while i <= n {
        let sq = i * i;
        sum += sq % 97;
        i += 1;
    }
    println!("{}", sum);
}
