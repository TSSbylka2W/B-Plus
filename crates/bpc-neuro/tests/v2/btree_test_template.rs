pub const TEST_BTREE: &str = r#"#[cfg(test)]
mod __bpc_v2_btree_tests {
    use super::*;
    use std::collections::BTreeMap;

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *state
    }

    fn op(tag: u64, key: u32, val: u32) -> u64 {
        (tag << 62) | (u64::from(key & 0x7fff_ffff) << 31) | u64::from(val & 0x7fff_ffff)
    }

    fn mix(hash: &mut u64, value: u32) {
        *hash = (*hash ^ u64::from(value)).wrapping_mul(0x100000001b3);
    }

    fn expected(ops: &[u64]) -> u64 {
        let mut tree: BTreeMap<u32, u32> = BTreeMap::new();
        let mut hash = 0xcbf29ce484222325u64;
        for raw in ops {
            let tag = raw >> 62;
            let key = ((raw >> 31) & 0x7fff_ffff) as u32;
            let val = (raw & 0x7fff_ffff) as u32;
            if tag == 0 {
                tree.insert(key, val);
            } else if tag == 1 {
                tree.remove(&key);
            } else if tag == 2 {
                for (k, v) in tree.range(key..=val) {
                    mix(&mut hash, *k);
                    mix(&mut hash, *v);
                }
            }
        }
        hash
    }

    fn run_ops(ops: &[u64]) -> u64 {
        let mut buf = [0u8; 16384];
        __FN__(&mut buf, ops)
    }

    #[test]
    fn fixed_buffer_btree_sequence() {
        let mut ops = Vec::new();
        let mut state: u64 = __SEED__;
        assert_eq!(run_ops(&ops), expected(&ops));
        for key in 0..120u32 {
            ops.push(op(0, key, key.wrapping_mul(7).wrapping_add(1)));
        }
        assert_eq!(run_ops(&ops), expected(&ops));
        for key in (0..120u32).step_by(2) {
            ops.push(op(1, key, 0));
            ops.push(op(2, 0, 130));
        }
        assert_eq!(run_ops(&ops), expected(&ops));
        for _ in 0..600 {
            let tag = next(&mut state) % 3;
            let key = (next(&mut state) % 140) as u32;
            let val = if tag == 2 {
                (next(&mut state) % 140) as u32
            } else {
                (next(&mut state) % 10000) as u32
            };
            let (lo, hi) = if key <= val { (key, val) } else { (val, key) };
            ops.push(op(tag, if tag == 2 { lo } else { key }, if tag == 2 { hi } else { val }));
        }
        assert_eq!(run_ops(&ops), expected(&ops));
    }

    #[test]
    fn fixed_buffer_btree_stress_and_edges() {
        let mut state: u64 = __SEED__ ^ 0x55aa;
        for round in 0..8u32 {
            let mut ops = Vec::new();
            let mut live = 0usize;
            for step in 0..260u32 {
                let tag = next(&mut state) % 4;
                let key = (next(&mut state) % u64::from(40 + round * 7 + 1)) as u32;
                let val = (next(&mut state) % 1000) as u32;
                if tag == 0 {
                    ops.push(op(0, key, val));
                    live += 1;
                } else if tag == 1 {
                    ops.push(op(1, key, 0));
                } else if tag == 2 {
                    let other = (next(&mut state) % 80) as u32;
                    let (lo, hi) = if key <= other { (key, other) } else { (other, key) };
                    ops.push(op(2, lo, hi));
                } else if step % 5 == 0 {
                    ops.push(op(0, 0, val));
                }
                if live > 200 {
                    live = 0;
                    ops.push(op(2, 0, u32::MAX & 0x7fff_ffff));
                }
            }
            assert_eq!(run_ops(&ops), expected(&ops), "round {round}");
        }
        let mut tiny = [0u8; 16];
        assert_eq!(__FN__(&mut tiny, &[op(0, 1, 1)]), 0);
        let mut empty = [0u8; 4096];
        assert_eq!(__FN__(&mut empty, &[]), 0xcbf29ce484222325);
        assert_eq!(__FN__(&mut empty, &[op(1, 7, 0), op(2, 0, 9)]), 0xcbf29ce484222325);
    }
}
"#;
