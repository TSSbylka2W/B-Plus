fn iabs(v: i64) -> i64 {
    if v < 0 { -v } else { v }
}

fn heuristic(cell: i64, goal: i64) -> i64 {
    let dx = iabs(cell % 128 - goal % 128);
    let dy = iabs(cell / 128 - goal / 128);
    dx + dy
}

fn build_grid(weights: &mut [i64]) {
    let mut rng: i64 = 1234567;
    let mut i: i64 = 0;
    while i < 16384 {
        rng = (rng.wrapping_mul(1103515245).wrapping_add(12345)) & 2147483647;
        let pick = (rng >> 8) % 11;
        if pick == 0 {
            weights[i as usize] = 0;
        } else {
            weights[i as usize] = ((rng >> 16) & 7) + 1;
        }
        i += 1;
    }
}

fn astar(
    weights: &[i64], g: &mut [i64], closed: &mut [i64],
    heap_f: &mut [i64], heap_cell: &mut [i64], stats: &mut [i64],
    start: i64, goal: i64,
) -> i64 {
    let mut i: i64 = 0;
    while i < 16384 {
        g[i as usize] = 1125899906842624;
        closed[i as usize] = 0;
        i += 1;
    }
    g[start as usize] = 0;
    heap_f[0] = heuristic(start, goal);
    heap_cell[0] = start;
    let mut size: i64 = 1;
    let mut visited: i64 = 0;
    let mut result: i64 = -1;
    while size > 0 {
        let top_f = heap_f[0];
        let cell = heap_cell[0];
        size -= 1;
        if size > 0 {
            let lf = heap_f[size as usize];
            let lc = heap_cell[size as usize];
            let mut pos: i64 = 0;
            let mut done = 0_i64;
            while done == 0 {
                let child = pos * 2 + 1;
                if child >= size {
                    done = 1;
                } else {
                    let mut best = child;
                    let right = child + 1;
                    if right < size && heap_f[right as usize] < heap_f[child as usize] { best = right; }
                    if heap_f[best as usize] < lf {
                        heap_f[pos as usize] = heap_f[best as usize];
                        heap_cell[pos as usize] = heap_cell[best as usize];
                        pos = best;
                    } else {
                        done = 1;
                    }
                }
            }
            heap_f[pos as usize] = lf;
            heap_cell[pos as usize] = lc;
        }
        if closed[cell as usize] != 0 { continue; }
        if top_f != g[cell as usize] + heuristic(cell, goal) { continue; }
        closed[cell as usize] = 1;
        visited += 1;
        if cell == goal { result = g[cell as usize]; break; }
        let cx = cell % 128;
        let cy = cell / 128;
        let mut d: i64 = 0;
        while d < 4 {
            let mut nx = cx;
            let mut ny = cy;
            if d == 0 { nx -= 1; }
            if d == 1 { nx += 1; }
            if d == 2 { ny -= 1; }
            if d == 3 { ny += 1; }
            if nx >= 0 && nx < 128 && ny >= 0 && ny < 128 {
                let nb = ny * 128 + nx;
                let w = weights[nb as usize];
                if w > 0 && closed[nb as usize] == 0 {
                    let cand = g[cell as usize] + w;
                    if cand < g[nb as usize] {
                        g[nb as usize] = cand;
                        if size < 66000 {
                            let h = cand + heuristic(nb, goal);
                            let mut pos = size;
                            while pos > 0 {
                                let parent = (pos - 1) / 2;
                                if heap_f[parent as usize] <= h { break; }
                                heap_f[pos as usize] = heap_f[parent as usize];
                                heap_cell[pos as usize] = heap_cell[parent as usize];
                                pos = parent;
                            }
                            heap_f[pos as usize] = h;
                            heap_cell[pos as usize] = nb;
                            size += 1;
                        }
                    }
                }
            }
            d += 1;
        }
    }
    stats[0] = visited;
    result
}

fn run_queries(
    weights: &mut [i64], g: &mut [i64], closed: &mut [i64],
    heap_f: &mut [i64], heap_cell: &mut [i64], stats: &mut [i64], count: i64,
) -> i64 {
    let mut checksum: i64 = 0;
    let mut q: i64 = 0;
    while q < count {
        let start = (q * 337 + 17) & 16383;
        let goal = (q * 911 + 8000) & 16383;
        if weights[start as usize] == 0 { weights[start as usize] = 1; }
        if weights[goal as usize] == 0 { weights[goal as usize] = 2; }
        let cost = astar(weights, g, closed, heap_f, heap_cell, stats, start, goal);
        checksum = (checksum * 131 + (cost + 1) * 17 + stats[0] + q) & 4294967295;
        q += 1;
    }
    checksum
}

fn main() {
    let mut weights = vec![0_i64; 16384];
    let mut g = vec![0_i64; 16384];
    let mut closed = vec![0_i64; 16384];
    let mut heap_f = vec![0_i64; 66000];
    let mut heap_cell = vec![0_i64; 66000];
    let mut stats = vec![0_i64; 2];
    build_grid(&mut weights);
    let checksum = run_queries(&mut weights, &mut g, &mut closed, &mut heap_f, &mut heap_cell, &mut stats, 200);
    println!("{}", checksum);
}
