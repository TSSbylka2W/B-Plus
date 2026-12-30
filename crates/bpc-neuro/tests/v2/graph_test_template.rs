pub const TEST_GRAPH: &str = r#"#[cfg(test)]
mod __bpc_v2_graph_tests {
    use super::*;

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *state
    }

    fn mix(hash: &mut u64, value: u64) {
        *hash = (*hash ^ value).wrapping_mul(0x100000001b3);
    }

    struct ModelResult {
        targets: Vec<u32>,
        order: Vec<i64>,
        dist: Vec<i64>,
        hash: u64,
    }

    fn model(n: usize, offsets: &[u32], base_targets: &[u32], weights: &[i64], source: usize) -> ModelResult {
        let m = base_targets.len();
        let mut targets = base_targets.to_vec();
        let mut active = vec![true; m];
        let mut hash = 0xcbf29ce484222325u64;
        loop {
            let order = topo(n, offsets, &targets, &active);
            if order.len() == n {
                break;
            }
            let mut best_edge = usize::MAX;
            let mut best_weight = 0i64;
            for u in 0..n {
                let start = offsets[u] as usize;
                let end = offsets[u + 1] as usize;
                for e in start..end {
                    if !active[e] {
                        continue;
                    }
                    let v = targets[e] as usize;
                    if v < n && reaches(v, u, n, offsets, &targets, &active) {
                        let w = weights[e];
                        if best_edge == usize::MAX || w < best_weight {
                            best_edge = e;
                            best_weight = w;
                        }
                    }
                }
            }
            active[best_edge] = false;
            targets[best_edge] = u32::MAX;
            mix(&mut hash, best_edge as u64);
            mix(&mut hash, best_weight as u64);
        }
        let order = topo(n, offsets, &targets, &active);
        let mut dist = vec![i64::MAX; n];
        let mut seen = vec![false; n];
        if source < n {
            dist[source] = 0;
        }
        for _ in 0..n {
            let mut picked = usize::MAX;
            let mut best = i64::MAX;
            for u in 0..n {
                if !seen[u] && dist[u] < best {
                    best = dist[u];
                    picked = u;
                }
            }
            if picked == usize::MAX || best == i64::MAX {
                break;
            }
            seen[picked] = true;
            for e in offsets[picked] as usize..offsets[picked + 1] as usize {
                if !active[e] {
                    continue;
                }
                let v = targets[e] as usize;
                if v < n {
                    let cand = best.wrapping_add(weights[e]);
                    if cand < dist[v] {
                        dist[v] = cand;
                    }
                }
            }
        }
        for value in &order {
            mix(&mut hash, *value as u64);
        }
        for value in &dist {
            mix(&mut hash, *value as u64);
        }
        ModelResult { targets, order, dist, hash }
    }

    fn topo(n: usize, offsets: &[u32], targets: &[u32], active: &[bool]) -> Vec<i64> {
        let mut indeg = vec![0i64; n];
        for u in 0..n {
            for e in offsets[u] as usize..offsets[u + 1] as usize {
                if active.get(e).copied().unwrap_or(false) {
                    let v = targets[e] as usize;
                    if v < n {
                        indeg[v] += 1;
                    }
                }
            }
        }
        let mut queue = Vec::new();
        for u in 0..n {
            if indeg[u] == 0 {
                queue.push(u);
            }
        }
        let mut head = 0usize;
        while head < queue.len() {
            let u = queue[head];
            head += 1;
            for e in offsets[u] as usize..offsets[u + 1] as usize {
                if active.get(e).copied().unwrap_or(false) {
                    let v = targets[e] as usize;
                    if v < n {
                        indeg[v] -= 1;
                        if indeg[v] == 0 {
                            queue.push(v);
                        }
                    }
                }
            }
        }
        queue.into_iter().map(|value| value as i64).collect()
    }

    fn reaches(start: usize, goal: usize, n: usize, offsets: &[u32], targets: &[u32], active: &[bool]) -> bool {
        if start == goal {
            return true;
        }
        let mut seen = vec![false; n];
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(u) = stack.pop() {
            for e in offsets[u] as usize..offsets[u + 1] as usize {
                if !active.get(e).copied().unwrap_or(false) {
                    continue;
                }
                let v = targets[e] as usize;
                if v == goal {
                    return true;
                }
                if v < n && !seen[v] {
                    seen[v] = true;
                    stack.push(v);
                }
            }
        }
        false
    }

    fn build_csr(n: usize, edges: &[(usize, usize, i64)]) -> (Vec<u32>, Vec<u32>, Vec<i64>) {
        let mut offsets = vec![0u32; n + 1];
        for &(u, _, _) in edges {
            offsets[u + 1] += 1;
        }
        for i in 0..n {
            offsets[i + 1] += offsets[i];
        }
        let mut targets = vec![0u32; edges.len()];
        let mut weights = vec![0i64; edges.len()];
        let mut cursor = offsets.clone();
        for &(u, v, w) in edges {
            let slot = cursor[u] as usize;
            targets[slot] = v as u32;
            weights[slot] = w;
            cursor[u] += 1;
        }
        (offsets, targets, weights)
    }

    fn check_case(n: usize, edges: &[(usize, usize, i64)], source: usize, label: &str) {
        let (offsets, targets, weights) = build_csr(n, edges);
        let expected = model(n, &offsets, &targets, &weights, source);
        let mut actual_targets = targets.clone();
        let mut actual_weights = weights.clone();
        let mut out = vec![-99i64; n * 4];
        let hash = __FN__(n as u32, &offsets, &mut actual_targets, &mut actual_weights, source as u32, &mut out);
        assert_eq!(hash, expected.hash, "hash {label}");
        assert_eq!(actual_targets, expected.targets, "targets {label}");
        assert_eq!(&out[n..n * 2], &expected.order[..], "order {label}");
        assert_eq!(&out[n * 2..n * 3], &expected.dist[..], "dist {label}");
    }

    #[test]
    fn graph_csr_cycle_break_topo_dijkstra() {
        let mut state: u64 = __SEED__;
        check_case(1, &[(0, 0, 3)], 0, "self-loop");
        check_case(1, &[], 0, "single");
        check_case(3, &[(0, 1, 5), (1, 2, 2), (2, 0, 9)], 0, "triangle");
        check_case(4, &[(0, 1, 1), (1, 0, 1), (2, 3, 1), (3, 2, 1), (1, 2, 7)], 0, "two-cycles");
        check_case(5, &[(0, 1, 2), (1, 2, 2), (2, 0, 2)], 4, "source-outside");
        let mut line = Vec::new();
        for i in 0..300usize {
            line.push((i, i + 1, ((i % 7) + 1) as i64));
        }
        line.push((299, 0, 4));
        check_case(300, &line, 0, "line-cycle");
        let mut case = 0usize;
        while case < 120 {
            let n = (next(&mut state) % 9 + 1) as usize;
            let mut edges = Vec::new();
            for u in 0..n {
                let count = (next(&mut state) % 4) as usize;
                for _ in 0..count {
                    let v = (next(&mut state) % n as u64) as usize;
                    let w = (next(&mut state) % 21) as i64;
                    edges.push((u, v, w));
                }
            }
            let source = (next(&mut state) % n as u64) as usize;
            check_case(n, &edges, source, &format!("fuzz {case}"));
            case += 1;
        }
    }
}
"#;
