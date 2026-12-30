pub const TEST_CONV: &str = r#"#[cfg(test)]
mod __bpc_v2_conv_tests {
    use super::*;

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *state
    }

    fn volume(shape: &[usize; 5]) -> usize {
        shape[0] * shape[1] * shape[2] * shape[3] * shape[4]
    }

    fn naive(dims: &[usize; 5], input: &[i64], kernel: &[i64], out: &mut [i64]) -> u64 {
        let d0 = dims[0] as i64;
        let d1 = dims[1] as i64;
        let d2 = dims[2] as i64;
        let d3 = dims[3] as i64;
        let d4 = dims[4] as i64;
        let mut hash = 0xcbf29ce484222325u64;
        for c0 in 0..d0 {
            for c1 in 0..d1 {
                for c2 in 0..d2 {
                    for c3 in 0..d3 {
                        for c4 in 0..d4 {
                            let mut sum = 0i64;
                            for k0 in 0..3i64 {
                                for k1 in 0..3i64 {
                                    for k2 in 0..3i64 {
                                        for k3 in 0..3i64 {
                                            for k4 in 0..3i64 {
                                                let p0 = c0 + k0 - 1;
                                                let p1 = c1 + k1 - 1;
                                                let p2 = c2 + k2 - 1;
                                                let p3 = c3 + k3 - 1;
                                                let p4 = c4 + k4 - 1;
                                                if p0 >= 0 && p0 < d0 && p1 >= 0 && p1 < d1
                                                    && p2 >= 0 && p2 < d2 && p3 >= 0 && p3 < d3
                                                    && p4 >= 0 && p4 < d4
                                                {
                                                    let off = ((((p0 as usize) * dims[1] + p1 as usize) * dims[2] + p2 as usize) * dims[3] + p3 as usize) * dims[4] + p4 as usize;
                                                    let k = ((((k0 as usize) * 3 + k1 as usize) * 3 + k2 as usize) * 3 + k3 as usize) * 3 + k4 as usize;
                                                    sum = sum.wrapping_add(input.get(off).copied().unwrap_or(0).wrapping_mul(kernel.get(k).copied().unwrap_or(0)));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            let off = ((((c0 as usize) * dims[1] + c1 as usize) * dims[2] + c2 as usize) * dims[3] + c3 as usize) * dims[4] + c4 as usize;
                            out[off] = sum;
                            hash = (hash ^ (sum as u64)).wrapping_mul(0x100000001b3);
                        }
                    }
                }
            }
        }
        hash
    }

    #[test]
    fn conv5d_tiled_matches_naive() {
        let mut state: u64 = __SEED__;
        let mut kernel = [0i64; 243];
        for slot in kernel.iter_mut() {
            let raw = next(&mut state) as i64;
            *slot = match raw % 23 {
                0 => i64::MAX,
                1 => i64::MIN,
                2 => 0,
                _ => raw % 17 - 8,
            };
        }
        let fixed = [[1usize, 1, 1, 1, 1], [2, 3, 2, 3, 2], [3, 3, 3, 3, 3], [1, 4, 1, 4, 1]];
        let mut cases = 0usize;
        while cases < 14 {
            let dims = if cases < fixed.len() {
                fixed[cases]
            } else {
                let mut shape = [1usize; 5];
                let mut axis = 0usize;
                while axis < 5 {
                    shape[axis] = (next(&mut state) % 3 + 1) as usize;
                    axis += 1;
                }
                shape
            };
            let total = volume(&dims);
            let mut input = Vec::new();
            for _ in 0..total {
                let raw = next(&mut state) as i64;
                input.push(match raw % 19 {
                    0 => i64::MAX,
                    1 => i64::MIN,
                    2 => 0,
                    _ => raw % 31 - 15,
                });
            }
            let mut expected = vec![0i64; total];
            let expected_hash = naive(&dims, &input, &kernel, &mut expected);
            let mut actual = vec![0i64; total];
            let actual_hash = __FN__(&dims, &input, &kernel, &mut actual);
            assert_eq!(actual_hash, expected_hash, "hash case {cases} dims={dims:?}");
            assert_eq!(actual, expected, "values case {cases} dims={dims:?}");
            cases += 1;
        }
        let ones = [1i64; 243];
        let unit = [1usize, 1, 1, 1, 1];
        let sample = [7i64];
        let mut out = [0i64; 1];
        let hash = __FN__(&unit, &sample, &ones, &mut out);
        assert_eq!(out, [7]);
        assert!(hash != 0);
        let mut corner_kernel = [0i64; 243];
        corner_kernel[242] = 1;
        let corner_dims = [2usize, 2, 2, 2, 2];
        let corner_input = [1i64; 32];
        let mut corner_out = [0i64; 32];
        __FN__(&corner_dims, &corner_input, &corner_kernel, &mut corner_out);
        assert_eq!(corner_out[0], 1, "kernel tail corner must contribute");
        let dims = [2usize, 2, 2, 2, 2];
        let input = [1i64; 32];
        let mut tiny = [0i64; 4];
        assert_eq!(__FN__(&dims, &input, &ones, &mut tiny), 0);
        let zero = [0usize, 2, 2, 2, 2];
        let mut out32 = [0i64; 32];
        assert_eq!(__FN__(&zero, &input, &ones, &mut out32), 0);
    }
}
"#;
