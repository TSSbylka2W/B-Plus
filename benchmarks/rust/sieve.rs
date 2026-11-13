fn main() {
    let n = 50_000usize;
    let mut flags = vec![false; n + 1];
    let mut i = 2usize;
    while i * i <= n {
        if !flags[i] {
            let mut j = i * i;
            while j <= n {
                flags[j] = true;
                j += i;
            }
        }
        i += 1;
    }
    let count = (2..=n).filter(|&k| !flags[k]).count();
    println!("{}", count);
}
