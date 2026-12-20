fn main() {
    let n: i64 = 32;
    println!("{}", fib(n));
}

fn fib(n: i64) -> i64 {
    if n <= 1 {
        return n;
    }
    let mut a: i64 = 0;
    let mut b: i64 = 1;
    let mut i: i64 = 2;
    while i <= n {
        let next: i64 = a + b;
        a = b;
        b = next;
        i += 1;
    }
    b
}
