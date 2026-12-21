#[derive(Clone, Copy)]
struct BvhNode {
    min_x: i64, min_y: i64, min_z: i64, max_x: i64, max_y: i64, max_z: i64, left: i64, right: i64, start: i64, count: i64,
}

fn height_at(ix: i64, iz: i64) -> i64 {
    let h = (ix * 7 + iz * 13 + ((ix * iz) & 31)) & 63;
    h * 128 + ((ix + iz) & 1) * 64
}

fn centroid_value(cent: &[i64], tri: i64, axis: i64) -> i64 {
    if tri < 0 || tri >= 8192 || axis < 0 || axis >= 3 { return 0; }
    cent[(axis * 8192 + tri) as usize]
}

fn order_value(order: &[i64], index: i64) -> i64 {
    if index < 0 || index >= 8192 { return -1; }
    order[index as usize]
}

fn order_set(order: &mut [i64], index: i64, value: i64) {
    if index < 0 || index >= 8192 { return; }
    order[index as usize] = value;
}

fn next_rand(rng: &mut i64) -> i64 {
    *rng = (*rng * 1103515245 + 12345) & 2147483647;
    *rng
}

fn fill_mesh(verts: &mut [i64], cent: &mut [i64], order: &mut [i64]) {
    let mut tri: i64 = 0; let mut iz: i64 = 0;
    while iz < 64 {
        let mut ix: i64 = 0;
        while ix < 64 {
            let mut px = [0_i64; 4];
            let mut py = [0_i64; 4];
            let mut pz = [0_i64; 4];
            px[0] = (ix - 32) * 1024; px[1] = px[0]; px[2] = (ix - 31) * 1024; px[3] = px[2];
            pz[0] = (iz - 32) * 1024; pz[1] = (iz - 31) * 1024; pz[2] = pz[1]; pz[3] = pz[0];
            py[0] = height_at(ix, iz); py[1] = height_at(ix, iz + 1);
            py[2] = height_at(ix + 1, iz + 1); py[3] = height_at(ix + 1, iz);
            let corners = [0_i64, 1, 2, 0, 2, 3];
            let mut part: i64 = 0;
            while part < 2 {
                if tri < 0 || tri >= 8192 { break; }
                let base = tri * 9;
                let mut cx: i64 = 0; let mut cy: i64 = 0; let mut cz: i64 = 0;
                let mut corner: i64 = 0;
                while corner < 3 {
                    let cid = corners[(part * 3 + corner) as usize];
                    if cid >= 0 && cid < 4 {
                        let vx = px[cid as usize];
                        let vy = py[cid as usize];
                        let vz = pz[cid as usize];
                        let p = (base + corner * 3) as usize;
                        verts[p] = vx; verts[p + 1] = vy; verts[p + 2] = vz;
                        cx += vx; cy += vy; cz += vz;
                    }
                    corner += 1;
                }
                cent[tri as usize] = cx;
                cent[(8192 + tri) as usize] = cy;
                cent[(16384 + tri) as usize] = cz;
                tri += 1;
                part += 1;
            }
            ix += 1;
        }
        iz += 1;
    }
    let mut index: i64 = 0;
    while index < 8192 {
        order[index as usize] = index;
        index += 1;
    }
}

fn sort_indices(cent: &[i64], order: &mut [i64], lo: i64, hi: i64, axis: i64) {
    let span = hi - lo;
    let mut gap = span / 2;
    while gap > 0 {
        let mut i = lo + gap;
        while i < hi {
            let current = order_value(order, i);
            let key = centroid_value(cent, current, axis);
            let mut j = i;
            while j >= lo + gap {
                let prev = order_value(order, j - gap);
                if centroid_value(cent, prev, axis) <= key { break; }
                order_set(order, j, prev);
                j -= gap;
            }
            order_set(order, j, current);
            i += 1;
        }
        gap /= 2;
    }
}

fn build_node(
    nodes: &mut Vec<BvhNode>, verts: &[i64], cent: &[i64], order: &mut [i64],
    lo: i64, hi: i64, counter: &mut i64,
) -> i64 {
    if lo < 0 || hi > 8192 || lo >= hi { return -1; }
    let node_id = *counter;
    if node_id < 0 || node_id >= 16400 { return -1; }
    *counter = node_id + 1;
    let mut bounds = [1000000000_i64, 1000000000, 1000000000, -1000000000, -1000000000, -1000000000];
    let mut k = lo;
    while k < hi {
        let tri = order_value(order, k);
        if tri >= 0 && tri < 8192 {
            let base = tri * 9;
            let mut corner: i64 = 0;
            while corner < 3 {
                let p = base + corner * 3;
                let px = verts[p as usize];
                let py = verts[(p + 1) as usize];
                let pz = verts[(p + 2) as usize];
                if px < bounds[0] { bounds[0] = px; }
                if py < bounds[1] { bounds[1] = py; }
                if pz < bounds[2] { bounds[2] = pz; }
                if px > bounds[3] { bounds[3] = px; }
                if py > bounds[4] { bounds[4] = py; }
                if pz > bounds[5] { bounds[5] = pz; }
                corner += 1;
            }
        }
        k += 1;
    }
    nodes.push(BvhNode {
        min_x: bounds[0], min_y: bounds[1], min_z: bounds[2], max_x: bounds[3], max_y: bounds[4], max_z: bounds[5],
        left: -1, right: -1, start: 0, count: 0,
    });
    if hi - lo <= 4 {
        nodes[node_id as usize].left = -1; nodes[node_id as usize].right = -1;
        nodes[node_id as usize].start = lo; nodes[node_id as usize].count = hi - lo;
        return node_id;
    }
    let ex = bounds[3] - bounds[0]; let ey = bounds[4] - bounds[1]; let ez = bounds[5] - bounds[2];
    let mut axis = 0_i64;
    if ey > ex && ey >= ez { axis = 1; }
    if ez > ex && ez > ey { axis = 2; }
    sort_indices(cent, order, lo, hi, axis);
    let span = hi - lo;
    let mid = lo + span / 2;
    let left = build_node(nodes, verts, cent, order, lo, mid, counter);
    let right = build_node(nodes, verts, cent, order, mid, hi, counter);
    nodes[node_id as usize].left = left; nodes[node_id as usize].right = right;
    nodes[node_id as usize].start = 0; nodes[node_id as usize].count = 0;
    node_id
}

fn aabb_hit(
    nodes: &[BvhNode], node_id: i64, ox: i64, oy: i64, oz: i64,
    dx: i64, dy: i64, dz: i64, limit_q: i64,
) -> bool {
    if node_id < 0 || node_id >= 16400 { return false; }
    let node = &nodes[node_id as usize];
    let low = [node.min_x, node.min_y, node.min_z];
    let high = [node.max_x, node.max_y, node.max_z];
    let orig = [ox, oy, oz];
    let dir = [dx, dy, dz];
    let mut near_n: i64 = 0; let mut near_d: i64 = 1;
    let mut far_n: i64 = limit_q; let mut far_d: i64 = 4096;
    let mut axis: i64 = 0;
    while axis < 3 {
        let d = dir[axis as usize];
        if d == 0 {
            if orig[axis as usize] < low[axis as usize] || orig[axis as usize] > high[axis as usize] {
                return false;
            }
        } else {
            let mut a = low[axis as usize] - orig[axis as usize];
            let mut b = high[axis as usize] - orig[axis as usize];
            let mut den = d;
            if den < 0 { let tmp = a; a = -b; b = -tmp; den = -den; }
            if a * near_d > near_n * den { near_n = a; near_d = den; }
            if b * far_d < far_n * den { far_n = b; far_d = den; }
            if near_n * far_d > far_n * near_d { return false; }
        }
        axis += 1;
    }
    near_n * far_d <= far_n * near_d
}

fn triangle_hit(
    verts: &[i64], tri: i64, ox: i64, oy: i64, oz: i64,
    dx: i64, dy: i64, dz: i64, limit_q: i64,
) -> i64 {
    if tri < 0 || tri >= 8192 { return 0; }
    let base = tri * 9;
    let ax = verts[base as usize]; let ay = verts[(base + 1) as usize]; let az = verts[(base + 2) as usize];
    let e1x = verts[(base + 3) as usize] - ax;
    let e1y = verts[(base + 4) as usize] - ay;
    let e1z = verts[(base + 5) as usize] - az;
    let e2x = verts[(base + 6) as usize] - ax;
    let e2y = verts[(base + 7) as usize] - ay;
    let e2z = verts[(base + 8) as usize] - az;
    let px = dy * e2z - dz * e2y;
    let py = dz * e2x - dx * e2z;
    let pz = dx * e2y - dy * e2x;
    let mut det = e1x * px + e1y * py + e1z * pz;
    if det == 0 { return 0; }
    let tx = ox - ax; let ty = oy - ay; let tz = oz - az;
    let mut un = tx * px + ty * py + tz * pz;
    let qx = ty * e1z - tz * e1y;
    let qy = tz * e1x - tx * e1z;
    let qz = tx * e1y - ty * e1x;
    let mut vn = dx * qx + dy * qy + dz * qz;
    let mut tn = e2x * qx + e2y * qy + e2z * qz;
    if det < 0 { det = -det; un = -un; vn = -vn; tn = -tn; }
    if un < 0 || vn < 0 || un + vn > det { return 0; }
    if tn <= 0 { return 0; }
    let tq = (tn * 4096) / det;
    if tq > 0 && tq < limit_q { return tq; }
    0
}

fn trace_one(
    nodes: &[BvhNode], verts: &[i64], order: &[i64],
    ox: i64, oy: i64, oz: i64, dx: i64, dy: i64, dz: i64,
) -> i64 {
    let mut stack = [0_i64; 64]; stack[0] = 0;
    let mut stack_size: i64 = 1;
    let mut best: i64 = 1099511627776;
    while stack_size > 0 {
        if stack_size > 64 { break; }
        stack_size -= 1;
        if stack_size < 0 || stack_size >= 64 { break; }
        let node_id = stack[stack_size as usize];
        if node_id < 0 || node_id >= 16400 { continue; }
        if !aabb_hit(nodes, node_id, ox, oy, oz, dx, dy, dz, best) { continue; }
        let left = nodes[node_id as usize].left;
        if left < 0 {
            let start = nodes[node_id as usize].start;
            let count = nodes[node_id as usize].count;
            let mut offset: i64 = 0;
            while offset < count {
                let tri = order_value(order, start + offset);
                let t = triangle_hit(verts, tri, ox, oy, oz, dx, dy, dz, best);
                if t > 0 { best = t; }
                offset += 1;
            }
        } else {
            let right = nodes[node_id as usize].right;
            if stack_size >= 0 && stack_size < 62 && right >= 0 {
                stack[stack_size as usize] = right;
                stack_size += 1;
            }
            if stack_size >= 0 && stack_size < 62 {
                stack[stack_size as usize] = left;
                stack_size += 1;
            }
        }
    }
    if best < 1099511627776 { return best; }
    -1
}

fn trace_rays(nodes: &[BvhNode], verts: &[i64], order: &[i64], rays: i64) -> i64 {
    let mut rng: i64 = 777777; let mut hits: i64 = 0; let mut sum_t: i64 = 0;
    let mut rolling: i64 = 0; let mut index: i64 = 0;
    while index < rays {
        let ox = ((next_rand(&mut rng) >> 8) & 65535) - 32768;
        let oz = ((next_rand(&mut rng) >> 8) & 65535) - 32768;
        let oy = 16384 + ((next_rand(&mut rng) >> 16) & 255) * 16;
        let mut dx = ((next_rand(&mut rng) >> 4) & 1023) - 512; let mut dz = ((next_rand(&mut rng) >> 4) & 1023) - 512;
        let dy = -768 - ((next_rand(&mut rng) >> 12) & 255);
        if dx > -20 && dx < 20 { dx = 32; }
        if dz > -20 && dz < 20 { dz = 48; }
        let t = trace_one(nodes, verts, order, ox, oy, oz, dx, dy, dz);
        if t > 0 {
            hits += 1; sum_t += t;
            rolling = (rolling * 131 + t + 17) & 4294967295;
        } else {
            rolling = (rolling * 131 + 3) & 4294967295;
        }
        index += 1;
    }
    (rolling + hits * 7919 + (sum_t & 4294967295)) & 4294967295
}

fn main() {
    let mut verts = vec![0_i64; 9 * 8192];
    let mut cent = vec![0_i64; 3 * 8192];
    let mut order = vec![0_i64; 8192];
    let mut nodes: Vec<BvhNode> = Vec::new();
    fill_mesh(&mut verts, &mut cent, &mut order);
    let mut counter: i64 = 0;
    let root = build_node(&mut nodes, &verts, &cent, &mut order, 0, 8192, &mut counter);
    if root < 0 { println!("0"); return; }
    let checksum = trace_rays(&nodes, &verts, &order, 60000);
    println!("{}", checksum);
}
