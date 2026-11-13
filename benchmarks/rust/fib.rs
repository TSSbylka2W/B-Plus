fn main() {
    let n: i64 = 32;
    println!("{}", fib(n));
}

fn fib(n: i64) -> i64 {
    if n <= 1 { return n; }
    fib(n - 1) + fib(n - 2)
}
