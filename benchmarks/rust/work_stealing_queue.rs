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
        handles.push(thread::spawn(move || loop {
            let id = next.fetch_add(1, Ordering::SeqCst);
            if id >= 512 {
                break;
            }
            let cost: i64 = (((id.wrapping_mul(2_654_435_761)) & 1023) + 1) * 400;
            let mut k: i64 = id * 131 + 7;
            let mut s: i64 = 0;
            let mut count: i64 = 0;
            while count < cost {
                let x: i64 = (k
                    .wrapping_mul(1_103_515_245)
                    .wrapping_add(12_345))
                    & 2_147_483_647;
                s = (s.wrapping_add((x % 97) * (k & 15))) & 0xffff_ffff;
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
