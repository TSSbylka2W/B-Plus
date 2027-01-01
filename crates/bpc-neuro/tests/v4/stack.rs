use super::support::{check_baseline, check_seed_source};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

pub const REFERENCE_STACK: &str = r"use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub struct TaggedStack {
    head: AtomicU64,
    free: AtomicU64,
    slots: [AtomicU32; 64],
    next: [AtomicU32; 64],
}

impl TaggedStack {
    pub fn new() -> Self {
        let mut next = [const { AtomicU32::new(0) }; 64];
        for index in 0..63usize {
            if let Some(cell) = next.get(index) {
                cell.store((index + 2) as u32, Ordering::Relaxed);
            }
        }
        Self {
            head: AtomicU64::new(0),
            free: AtomicU64::new(1_u64 << 32),
            slots: [const { AtomicU32::new(0) }; 64],
            next,
        }
    }

    pub fn push(&self, value: u32) -> bool {
        let mut free = self.free.load(Ordering::Acquire);
        let index = (free >> 32) as usize;
        if index == 0 {
            return false;
        }
        let slot_index = index - 1;
        loop {
            let next = self.next.get(slot_index).map_or(0, |cell| cell.load(Ordering::Relaxed));
            let tag = free as u32;
            let desired = (u64::from(next) << 32) | u64::from(tag.wrapping_add(1));
            match self
                .free
                .compare_exchange_weak(free, desired, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => break,
                Err(actual) => free = actual,
            }
        }
        let mut head = self.head.load(Ordering::Acquire);
        loop {
            let head_index = (head >> 32) as u32;
            let head_tag = head as u32;
            if let Some(slot) = self.slots.get(slot_index) {
                slot.store(value, Ordering::Relaxed);
            } else {
                return false;
            }
            if let Some(link) = self.next.get(slot_index) {
                link.store(head_index, Ordering::Relaxed);
            } else {
                return false;
            }
            let desired =
                (u64::from((slot_index + 1) as u32) << 32) | u64::from(head_tag.wrapping_add(1));
            match self
                .head
                .compare_exchange_weak(head, desired, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return true,
                Err(actual) => head = actual,
            }
        }
    }

    pub fn pop(&self) -> Option<u32> {
        let mut head = self.head.load(Ordering::Acquire);
        loop {
            let index = (head >> 32) as usize;
            if index == 0 {
                return None;
            }
            let slot_index = index - 1;
            let next = self.next.get(slot_index).map_or(0, |cell| cell.load(Ordering::Relaxed));
            let value = self.slots.get(slot_index).map_or(0, |cell| cell.load(Ordering::Relaxed));
            let tag = head as u32;
            let desired = (u64::from(next) << 32) | u64::from(tag.wrapping_add(1));
            match self
                .head
                .compare_exchange_weak(head, desired, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return Some(self.recycle(slot_index, value)),
                Err(actual) => head = actual,
            }
        }
    }

    fn recycle(&self, slot_index: usize, value: u32) -> u32 {
        let mut free = self.free.load(Ordering::Acquire);
        loop {
            let free_tag = free as u32;
            if let Some(link) = self.next.get(slot_index) {
                link.store((free >> 32) as u32, Ordering::Relaxed);
            }
            let next_index = (slot_index + 1) as u32;
            let desired = (u64::from(next_index) << 32) | u64::from(free_tag.wrapping_add(1));
            match self
                .free
                .compare_exchange_weak(free, desired, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return value,
                Err(actual) => free = actual,
            }
        }
    }
}
";

pub const TEST_STACK: &str = r#"#[cfg(test)]
mod __bpc_v4_stack_tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    const SEED: u64 = __SEED__;

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *state
    }

    fn mark(seen: &[AtomicU64; 4], value: u32) {
        assert!(value > 0 && value <= 256);
        let index = (value - 1) as usize;
        let word = index / 64;
        let bit = 1_u64 << (index % 64);
        let previous = seen[word].fetch_or(bit, Ordering::AcqRel);
        assert_eq!(previous & bit, 0, "duplicate value {value}");
    }

    #[test]
    fn sequential_capacity_and_lifo() {
        let stack = TaggedStack::new();
        for value in 1..=64u32 {
            assert!(stack.push(value));
        }
        assert!(!stack.push(65));
        for value in (1..=64u32).rev() {
            assert_eq!(stack.pop(), Some(value));
        }
        assert_eq!(stack.pop(), None);
        assert!(stack.push(99));
        assert_eq!(stack.pop(), Some(99));
    }

    #[test]
    fn tagged_stack_threads_aba_stress() {
        let threads = 4 + (SEED % 5) as usize;
        let per_thread = 32usize;
        let total = threads * per_thread;
        let stack = TaggedStack::new();
        let seen = [const { AtomicU64::new(0) }; 4];
        std::thread::scope(|scope| {
            for thread in 0..threads {
                let stack_ref = &stack;
                let seen_ref = &seen;
                scope.spawn(move || {
                    let mut state = SEED ^ ((thread as u64) + 1);
                    for slot in 0..per_thread {
                        let value = (thread * per_thread + slot + 1) as u32;
                        while !stack_ref.push(value) {
                            std::hint::spin_loop();
                        }
                        let _ = next(&mut state);
                        if let Some(popped) = stack_ref.pop() {
                            mark(seen_ref, popped);
                        } else {
                            std::hint::spin_loop();
                        }
                    }
                });
            }
        });
        while let Some(value) = stack.pop() {
            mark(&seen, value);
        }
        let mut count = 0usize;
        for word in &seen {
            count += word.load(Ordering::Acquire).count_ones() as usize;
        }
        assert_eq!(count, total);
        assert_eq!(stack.pop(), None);
    }
}
"#;

pub fn task(seed: u64) -> (AgentTask, String) {
    let tests = TEST_STACK.replace("__SEED__", &format!("{seed}_u64"));
    let task = AgentTask::new(CodeLanguage::Rust, "src/v4_stack.rs", "pub struct TaggedStack")
        .with_test(&tests)
        .with_prompt(
            "bounded lock-free Treiber stack with fixed 64 slot array zero allocation, 64-bit tagged head and free list packing (index << 32) | tag to prevent ABA, new, push returning bool, pop returning Option<u32>, LIFO order and safe concurrent push and pop under eight threads",
        )
        .with_quality(QualityPolicy::no_alloc());
    (task, REFERENCE_STACK.to_owned())
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "v4-stack-reference"),
        "reference tagged atomic stack oracle rejected"
    );
}

pub fn run(seed: u64) -> (bool, String) {
    verify_oracles(seed);
    let (task, _) = task(seed);
    let origin = check_baseline(&task, "v4-tagged-stack", seed);
    (!origin.is_empty(), origin)
}
