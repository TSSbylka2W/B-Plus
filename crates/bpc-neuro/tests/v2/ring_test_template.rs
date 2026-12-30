pub const TEST_RING: &str = r#"#[cfg(test)]
mod __bpc_v2_ring_tests {
    use super::*;
    use std::collections::VecDeque;
    use std::mem::{align_of, offset_of};
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *state
    }

    fn mix(hash: &mut u64, value: u64) {
        *hash = (*hash ^ value).wrapping_mul(0x100000001b3);
    }

    fn model(capacity: usize, ops: &[u64]) -> u64 {
        let cap = capacity.min(64);
        let mut queue: VecDeque<u64> = VecDeque::new();
        let mut hash = 0xcbf29ce484222325u64;
        for raw in ops {
            if raw & (1u64 << 63) == 0 {
                if queue.len() < cap {
                    queue.push_back(*raw);
                    mix(&mut hash, 1);
                } else {
                    mix(&mut hash, 0);
                }
            } else if let Some(value) = queue.pop_front() {
                mix(&mut hash, value);
            } else {
                mix(&mut hash, u64::MAX);
            }
        }
        hash
    }

    #[test]
    fn ring_layout_alignment_and_model() {
        assert_eq!(align_of::<__RING__>(), 64);
        assert_eq!(offset_of!(__RING__, head), 0);
        assert_eq!(offset_of!(__RING__, tail), 64);
        assert!(offset_of!(__RING__, slots) >= 128);
        let mut state: u64 = __SEED__;
        for case in 0..40u32 {
            let capacity = (next(&mut state) % 70) as u32;
            let mut ops = Vec::new();
            let len = (next(&mut state) % 120) as usize;
            for _ in 0..len {
                let raw = next(&mut state);
                if raw & (1u64 << 63) == 0 {
                    ops.push(raw >> 1);
                } else {
                    ops.push((1u64 << 63) | (raw >> 1));
                }
            }
            assert_eq!(__FN__(capacity, &ops), model(capacity as usize, &ops), "case {case}");
        }
        let mut wrap = Vec::new();
        for i in 0..130u64 {
            wrap.push(i + 1);
        }
        for _ in 0..130u64 {
            wrap.push(1u64 << 63);
        }
        assert_eq!(__FN__(7, &wrap), model(7, &wrap));
    }

    #[test]
    fn ring_counter_wraparound_and_errors() {
        let ring = __RING__::new(4);
        assert_eq!(ring.pop(), None);
        ring.head.store(u64::MAX - 2, Ordering::Relaxed);
        ring.tail.store(u64::MAX - 2, Ordering::Relaxed);
        for value in 0..4u64 {
            assert!(ring.push(100 + value));
        }
        assert!(!ring.push(999));
        for value in 0..4u64 {
            assert_eq!(ring.pop(), Some(100 + value));
        }
        assert_eq!(ring.pop(), None);
        let empty = __RING__::new(0);
        assert!(!empty.push(7));
        assert_eq!(empty.pop(), None);
    }

    #[test]
    fn ring_spsc_threads_wrap_sequence() {
        let ring = Arc::new(__RING__::new(64));
        let total = 20000u64;
        let producer_ring = Arc::clone(&ring);
        let producer = std::thread::spawn(move || {
            let mut produced = 0u64;
            while produced < total {
                if producer_ring.push(produced) {
                    produced += 1;
                } else {
                    std::hint::spin_loop();
                }
            }
        });
        let mut received = 0u64;
        let mut sum = 0u64;
        while received < total {
            if let Some(value) = ring.pop() {
                assert_eq!(value, received);
                sum = sum.wrapping_add(value);
                received += 1;
            } else {
                std::hint::spin_loop();
            }
        }
        assert!(producer.join().is_ok());
        let expected = total.wrapping_mul(total.wrapping_sub(1)) / 2;
        assert_eq!(sum, expected);
        assert_eq!(ring.pop(), None);
    }
}
"#;
