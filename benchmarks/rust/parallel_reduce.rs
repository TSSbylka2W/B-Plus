use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::thread;

fn main() {
    let next = Arc::new(AtomicI64::new(0));
    let result = Arc::new(AtomicI64::new(0));
    let done = Arc::new(AtomicI64::new(0));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let next = Arc::clone(&next);
        let result = Arc::clone(&result);
        let done = Arc::clone(&done);
        handles.push(thread::spawn(move || {
            let id = next.fetch_add(1, Ordering::SeqCst);
            let mut k: i64 = id * 2_000_000;
            let mut s: i64 = 0;
            let mut count: i64 = 0;
            while count < 2_000_000 {
                let x: i64 = (k.wrapping_mul(1_103_515_245).wrapping_add(12_345)) & 2_147_483_647;
                s = s.wrapping_add((x % 97) * (k & 15));
                k += 1;
                count += 1;
            }
            result.fetch_add(s, Ordering::SeqCst);
            done.fetch_add(1, Ordering::SeqCst);
        }));
    }
    for handle in handles {
        let _ = handle.join();
    }
    println!("{}", result.load(Ordering::SeqCst));
}
