fn main() {
    let n: i64 = 50_000_000;
    let mut sum: i64 = 0;
    let mut i: i64 = 1;
    while i <= n {
        sum += i;
        i += 1;
    }
    println!("{}", sum);
}
