use std::collections::VecDeque;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

const CAPACITY: usize = 1024;
const TOTAL: i64 = 200000;

struct State {
    items: VecDeque<i64>,
    closed: bool,
}

struct Shared {
    state: Mutex<State>,
    not_empty: Condvar,
    not_full: Condvar,
    next_seq: AtomicI64,
    sum: AtomicI64,
    consumed: AtomicI64,
}

fn transform(x: i64) -> i64 {
    let mut h = ((x + 1) * 2654435761) & 4294967295;
    h = (h ^ (h >> 16)) & 65535;
    h = (h * 40503 + x * 97) & 1048575;
    h + 1
}

fn lock_state(shared: &Shared) -> std::sync::MutexGuard<'_, State> {
    match shared.state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn producer(shared: Arc<Shared>) -> i64 {
    loop {
        let seq = shared.next_seq.fetch_add(1, Ordering::SeqCst);
        if seq >= TOTAL {
            break;
        }
        let value = transform(seq);
        let mut state = lock_state(&shared);
        while state.items.len() >= CAPACITY {
            state = match shared.not_full.wait(state) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
        state.items.push_back(value);
        drop(state);
        shared.not_empty.notify_one();
    }
    0
}

fn consumer(shared: Arc<Shared>) -> i64 {
    loop {
        if shared.consumed.load(Ordering::SeqCst) >= TOTAL {
            break;
        }
        let mut state = lock_state(&shared);
        while state.items.is_empty() && !state.closed {
            state = match shared.not_empty.wait(state) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
        let value = match state.items.pop_front() {
            Some(value) => value,
            None => break,
        };
        drop(state);
        shared.not_full.notify_one();
        let out = transform(value);
        shared.sum.fetch_add(out, Ordering::SeqCst);
        shared.consumed.fetch_add(1, Ordering::SeqCst);
    }
    0
}

fn main() {
    let shared = Arc::new(Shared {
        state: Mutex::new(State {
            items: VecDeque::with_capacity(CAPACITY),
            closed: false,
        }),
        not_empty: Condvar::new(),
        not_full: Condvar::new(),
        next_seq: AtomicI64::new(0),
        sum: AtomicI64::new(0),
        consumed: AtomicI64::new(0),
    });
    let mut producers = Vec::with_capacity(4);
    let mut consumers = Vec::with_capacity(4);
    for _ in 0..4 {
        let handle = Arc::clone(&shared);
        producers.push(std::thread::spawn(move || producer(handle)));
    }
    for _ in 0..4 {
        let handle = Arc::clone(&shared);
        consumers.push(std::thread::spawn(move || consumer(handle)));
    }
    for handle in producers {
        let _ = handle.join();
    }
    {
        let mut state = lock_state(&shared);
        state.closed = true;
    }
    shared.not_empty.notify_all();
    for handle in consumers {
        let _ = handle.join();
    }
    let result = shared.sum.load(Ordering::SeqCst);
    let consumed = shared.consumed.load(Ordering::SeqCst);
    let next_seq = shared.next_seq.load(Ordering::SeqCst);
    let checksum = (result + consumed * 131 + next_seq * 17) & 4294967295;
    println!("{}", checksum);
}
