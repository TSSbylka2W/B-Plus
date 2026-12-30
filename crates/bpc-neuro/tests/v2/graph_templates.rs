pub const REFERENCE_GRAPH: &str = r"pub fn __FN__(n: u32, offsets: &[u32], targets: &mut [u32], weights: &mut [i64], source: u32, out: &mut [i64]) -> u64 {
    let nodes = n as usize;
    if nodes == 0 {
        return 0;
    }
    if offsets.len() < nodes + 1 || out.len() < nodes * 4 {
        return 0;
    }
    let removed = break_cycles(nodes, offsets, targets, weights, out);
    let visited = kahn(nodes, offsets, targets, out, nodes);
    if visited != nodes {
        return 0;
    }
    let dist_base = nodes * 2;
    let seen_base = nodes * 3;
    let mut i = 0usize;
    while i < nodes {
        out_set(out, dist_base + i, i64::MAX);
        out_set(out, seen_base + i, 0);
        i += 1;
    }
    let src = source as usize;
    if src < nodes {
        out_set(out, dist_base + src, 0);
    }
    let mut step = 0usize;
    while step < nodes {
        let mut picked = usize::MAX;
        let mut best = i64::MAX;
        let mut u = 0usize;
        while u < nodes {
            if out_get(out, seen_base + u) == 0 {
                let du = out_get(out, dist_base + u);
                if du < best {
                    best = du;
                    picked = u;
                }
            }
            u += 1;
        }
        if picked == usize::MAX || best == i64::MAX {
            break;
        }
        out_set(out, seen_base + picked, 1);
        let bound = targets.len().min(weights.len());
        let (start, end) = edge_range(offsets, picked, bound);
        let mut e = start;
        while e < end {
            let target = targets.get(e).copied().unwrap_or(u32::MAX);
            if (target as usize) < nodes {
                let v = target as usize;
                let weight = weights.get(e).copied().unwrap_or(0);
                let cand = best.wrapping_add(weight);
                if cand < out_get(out, dist_base + v) {
                    out_set(out, dist_base + v, cand);
                }
            }
            e += 1;
        }
        step += 1;
    }
    let mut hash = removed;
    let mut k = 0usize;
    while k < nodes {
        mix(&mut hash, out_get(out, nodes + k) as u64);
        k += 1;
    }
    k = 0;
    while k < nodes {
        mix(&mut hash, out_get(out, dist_base + k) as u64);
        k += 1;
    }
    hash
}

fn out_get(out: &[i64], index: usize) -> i64 {
    out.get(index).copied().unwrap_or(0)
}

fn out_set(out: &mut [i64], index: usize, value: i64) {
    if let Some(cell) = out.get_mut(index) {
        *cell = value;
    }
}

fn mix(hash: &mut u64, value: u64) {
    *hash = (*hash ^ value).wrapping_mul(0x100000001b3);
}

fn edge_range(offsets: &[u32], vertex: usize, bound: usize) -> (usize, usize) {
    let raw_start = offsets.get(vertex).copied().unwrap_or(0) as usize;
    let raw_end = offsets.get(vertex.wrapping_add(1)).copied().unwrap_or(0) as usize;
    let start = if raw_start > bound { bound } else { raw_start };
    let end = if raw_end > bound { bound } else { raw_end };
    if end < start { (start, start) } else { (start, end) }
}

fn kahn(n: usize, offsets: &[u32], targets: &[u32], out: &mut [i64], order_base: usize) -> usize {
    let mut u = 0usize;
    while u < n {
        out_set(out, u, 0);
        u += 1;
    }
    let bound = targets.len();
    let mut u = 0usize;
    while u < n {
        let (start, end) = edge_range(offsets, u, bound);
        let mut e = start;
        while e < end {
            let target = targets.get(e).copied().unwrap_or(u32::MAX);
            if (target as usize) < n {
                let v = target as usize;
                let deg = out_get(out, v);
                out_set(out, v, deg.saturating_add(1));
            }
            e += 1;
        }
        u += 1;
    }
    let mut head = 0usize;
    let mut tail = 0usize;
    let mut v = 0usize;
    while v < n {
        if out_get(out, v) == 0 {
            out_set(out, order_base + tail, v as i64);
            tail += 1;
        }
        v += 1;
    }
    while head < tail {
        let vertex = out_get(out, order_base + head) as usize;
        head += 1;
        let (start, end) = edge_range(offsets, vertex, bound);
        let mut e = start;
        while e < end {
            let target = targets.get(e).copied().unwrap_or(u32::MAX);
            if (target as usize) < n {
                let w = target as usize;
                let deg = out_get(out, w).saturating_sub(1);
                out_set(out, w, deg);
                if deg == 0 {
                    out_set(out, order_base + tail, w as i64);
                    tail += 1;
                }
            }
            e += 1;
        }
    }
    tail
}

fn reachable(start: usize, goal: usize, n: usize, offsets: &[u32], targets: &[u32], out: &mut [i64]) -> bool {
    if start == goal {
        return true;
    }
    let mut i = 0usize;
    while i < n {
        out_set(out, i, 0);
        i += 1;
    }
    let stack_base = n;
    let mut tail = 0usize;
    out_set(out, stack_base, start as i64);
    out_set(out, start, 1);
    tail += 1;
    let bound = targets.len();
    while tail > 0 {
        tail -= 1;
        let vertex = out_get(out, stack_base + tail) as usize;
        let (first, end) = edge_range(offsets, vertex, bound);
        let mut e = first;
        while e < end {
            let target = targets.get(e).copied().unwrap_or(u32::MAX);
            if (target as usize) < n {
                let next = target as usize;
                if next == goal {
                    return true;
                }
                if out_get(out, next) == 0 {
                    out_set(out, next, 1);
                    out_set(out, stack_base + tail, next as i64);
                    tail += 1;
                }
            }
            e += 1;
        }
    }
    false
}

fn break_cycles(n: usize, offsets: &[u32], targets: &mut [u32], weights: &[i64], out: &mut [i64]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    let bound = targets.len().min(weights.len());
    loop {
        if kahn(n, offsets, targets, out, n) == n {
            break;
        }
        let mut best_edge = usize::MAX;
        let mut best_weight = 0i64;
        let mut u = 0usize;
        while u < n {
            let (start, end) = edge_range(offsets, u, bound);
            let mut e = start;
            while e < end {
                let target = targets.get(e).copied().unwrap_or(u32::MAX);
                let v = target as usize;
                if v < n && reachable(v, u, n, offsets, targets, out) {
                    let weight = weights.get(e).copied().unwrap_or(0);
                    if best_edge == usize::MAX || weight < best_weight {
                        best_edge = e;
                        best_weight = weight;
                    }
                }
                e += 1;
            }
            u += 1;
        }
        if best_edge == usize::MAX {
            break;
        }
        if let Some(cell) = targets.get_mut(best_edge) {
            *cell = u32::MAX;
        }
        mix(&mut hash, best_edge as u64);
        mix(&mut hash, best_weight as u64);
    }
    hash
}
";
