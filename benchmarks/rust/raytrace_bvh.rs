const TOTAL_BYTES: i64 = 2_164_488;
const CENT_BASE: i64 = 589_824;
const ORDER_BASE: i64 = 786_432;
const NODE_BASE: i64 = 851_968;
const NODE_STRIDE: i64 = 80;
const COUNTER_OFFSET: i64 = 2_163_968;
const STACK_OFFSET: i64 = 2_163_976;
const TRIANGLE_COUNT: i64 = 8_192;
const SLOT_BYTES: i64 = 8;
const MISSING: i64 = -1;

fn read_slot(arena: &[i64], byte_offset: i64) -> i64 {
    if byte_offset < 0 || byte_offset >= TOTAL_BYTES {
        return 0;
    }
    arena[(byte_offset >> 3) as usize]
}

fn write_slot(arena: &mut [i64], byte_offset: i64, value: i64) {
    if byte_offset < 0 || byte_offset >= TOTAL_BYTES {
        return;
    }
    arena[(byte_offset >> 3) as usize] = value;
}

fn height_at(ix: i64, iz: i64) -> i64 {
    let h = (ix * 7 + iz * 13 + ((ix * iz) & 31)) & 63;
    h * 128 + ((ix + iz) & 1) * 64
}

fn centroid_value(arena: &[i64], tri: i64, axis: i64) -> i64 {
    if tri < 0 || tri >= TRIANGLE_COUNT || axis < 0 || axis >= 3 {
        return 0;
    }
    read_slot(arena, CENT_BASE + (axis * TRIANGLE_COUNT + tri) * SLOT_BYTES)
}

fn order_value(arena: &[i64], index: i64) -> i64 {
    if index < 0 || index >= TRIANGLE_COUNT {
        return MISSING;
    }
    read_slot(arena, ORDER_BASE + index * SLOT_BYTES)
}

fn order_set(arena: &mut [i64], index: i64, value: i64) {
    if index < 0 || index >= TRIANGLE_COUNT {
        return;
    }
    write_slot(arena, ORDER_BASE + index * SLOT_BYTES, value);
}

fn next_rand(value: i64) -> i64 {
    (value * 1_103_515_245 + 12_345) & 2_147_483_647
}

fn mesh_corner_id(part_index: i64, corner_index: i64) -> i64 {
    if corner_index == 0 {
        return 0;
    }
    if part_index == 0 {
        return corner_index;
    }
    corner_index + 1
}

fn mesh_corner_x(cell_x: i64, corner_id: i64) -> i64 {
    if corner_id <= 1 {
        return (cell_x - 32) * 1024;
    }
    (cell_x - 31) * 1024
}

fn mesh_corner_z(cell_z: i64, corner_id: i64) -> i64 {
    if corner_id == 0 || corner_id == 3 {
        return (cell_z - 32) * 1024;
    }
    (cell_z - 31) * 1024
}

fn mesh_corner_y(cell_x: i64, cell_z: i64, corner_id: i64) -> i64 {
    if corner_id == 0 {
        return height_at(cell_x, cell_z);
    }
    if corner_id == 1 {
        return height_at(cell_x, cell_z + 1);
    }
    if corner_id == 2 {
        return height_at(cell_x + 1, cell_z + 1);
    }
    height_at(cell_x + 1, cell_z)
}

fn fill_triangle(arena: &mut [i64], triangle_index: i64, cell_x: i64, cell_z: i64, part: i64) {
    let triangle_slot_base = triangle_index * 9;
    let mut sum_x = 0_i64;
    let mut sum_y = 0_i64;
    let mut sum_z = 0_i64;
    let mut corner = 0_i64;
    while corner < 3 {
        let corner_id = mesh_corner_id(part, corner);
        if corner_id >= 0 && corner_id < 4 {
            let vx = mesh_corner_x(cell_x, corner_id);
            let vy = mesh_corner_y(cell_x, cell_z, corner_id);
            let vz = mesh_corner_z(cell_z, corner_id);
            let vertex_offset = (triangle_slot_base + corner * 3) * SLOT_BYTES;
            write_slot(arena, vertex_offset, vx);
            write_slot(arena, vertex_offset + SLOT_BYTES, vy);
            write_slot(arena, vertex_offset + 2 * SLOT_BYTES, vz);
            sum_x += vx;
            sum_y += vy;
            sum_z += vz;
        }
        corner += 1;
    }
    write_slot(arena, CENT_BASE + triangle_index * SLOT_BYTES, sum_x);
    write_slot(arena, CENT_BASE + (TRIANGLE_COUNT + triangle_index) * SLOT_BYTES, sum_y);
    write_slot(arena, CENT_BASE + (2 * TRIANGLE_COUNT + triangle_index) * SLOT_BYTES, sum_z);
}

fn fill_mesh(arena: &mut [i64]) {
    let mut tri = 0_i64;
    while tri < TRIANGLE_COUNT {
        let cell_index = tri / 2;
        let part = tri % 2;
        let cell_z = cell_index / 64;
        let cell_x = cell_index % 64;
        fill_triangle(arena, tri, cell_x, cell_z, part);
        tri += 1;
    }
    let mut index = 0_i64;
    while index < TRIANGLE_COUNT {
        order_set(arena, index, index);
        index += 1;
    }
}

fn shift_shell(arena: &mut [i64], range_start: i64, gap: i64, start_index: i64, axis: i64) -> i64 {
    let mut j = start_index;
    let start_triangle = order_value(arena, start_index);
    let key = centroid_value(arena, start_triangle, axis);
    while j - gap >= range_start {
        let prev = order_value(arena, j - gap);
        let prev_key = centroid_value(arena, prev, axis);
        if prev_key <= key {
            break;
        }
        order_set(arena, j, prev);
        j -= gap;
    }
    j
}

fn sort_indices(arena: &mut [i64], range_start: i64, range_end: i64, axis: i64) {
    let span = range_end - range_start;
    let mut gap = span / 2;
    while gap > 0 {
        let mut i = range_start + gap;
        while i < range_end {
            let current = order_value(arena, i);
            let j = shift_shell(arena, range_start, gap, i, axis);
            order_set(arena, j, current);
            i += 1;
        }
        gap /= 2;
    }
}

fn init_node_bounds(arena: &mut [i64], node_id: i64) {
    let node_offset = NODE_BASE + node_id * NODE_STRIDE;
    write_slot(arena, node_offset, 1_000_000_000);
    write_slot(arena, node_offset + 8, 1_000_000_000);
    write_slot(arena, node_offset + 16, 1_000_000_000);
    write_slot(arena, node_offset + 24, -1_000_000_000);
    write_slot(arena, node_offset + 32, -1_000_000_000);
    write_slot(arena, node_offset + 40, -1_000_000_000);
}

fn update_node_bounds(arena: &mut [i64], node_id: i64, px: i64, py: i64, pz: i64) {
    let base = NODE_BASE + node_id * NODE_STRIDE;
    if px < read_slot(arena, base) { write_slot(arena, base, px); }
    if py < read_slot(arena, base + 8) { write_slot(arena, base + 8, py); }
    if pz < read_slot(arena, base + 16) { write_slot(arena, base + 16, pz); }
    if px > read_slot(arena, base + 24) { write_slot(arena, base + 24, px); }
    if py > read_slot(arena, base + 32) { write_slot(arena, base + 32, py); }
    if pz > read_slot(arena, base + 40) { write_slot(arena, base + 40, pz); }
}

fn expand_node_bounds(arena: &mut [i64], node_id: i64, triangle_index: i64) {
    let base = triangle_index * 9;
    let mut corner = 0_i64;
    while corner < 3 {
        let offset = (base + corner * 3) * SLOT_BYTES;
        let px = read_slot(arena, offset);
        let py = read_slot(arena, offset + SLOT_BYTES);
        let pz = read_slot(arena, offset + 2 * SLOT_BYTES);
        update_node_bounds(arena, node_id, px, py, pz);
        corner += 1;
    }
}

fn choose_axis(ex: i64, ey: i64, ez: i64) -> i64 {
    let mut axis = 0_i64;
    if ey > ex && ey >= ez { axis = 1; }
    if ez > ex && ez > ey { axis = 2; }
    axis
}

fn build_node(arena: &mut [i64], range_start: i64, range_end: i64) -> i64 {
    if range_start < 0 || range_end > TRIANGLE_COUNT || range_start >= range_end {
        return MISSING;
    }
    let node_id = read_slot(arena, COUNTER_OFFSET);
    if node_id < 0 || node_id >= 16_400 {
        return MISSING;
    }
    write_slot(arena, COUNTER_OFFSET, node_id + 1);
    init_node_bounds(arena, node_id);
    let mut k = range_start;
    while k < range_end {
        let tri = order_value(arena, k);
        if tri >= 0 && tri < TRIANGLE_COUNT {
            expand_node_bounds(arena, node_id, tri);
        }
        k += 1;
    }
    let node_offset = NODE_BASE + node_id * NODE_STRIDE;
    let span = range_end - range_start;
    if span <= 4 {
        write_slot(arena, node_offset + 48, MISSING);
        write_slot(arena, node_offset + 56, MISSING);
        write_slot(arena, node_offset + 64, range_start);
        write_slot(arena, node_offset + 72, span);
        return node_id;
    }
    let ex = read_slot(arena, node_offset + 24) - read_slot(arena, node_offset);
    let ey = read_slot(arena, node_offset + 32) - read_slot(arena, node_offset + 8);
    let ez = read_slot(arena, node_offset + 40) - read_slot(arena, node_offset + 16);
    let axis = choose_axis(ex, ey, ez);
    sort_indices(arena, range_start, range_end, axis);
    let mid = range_start + span / 2;
    let left = build_node(arena, range_start, mid);
    let right = build_node(arena, mid, range_end);
    write_slot(arena, node_offset + 48, left);
    write_slot(arena, node_offset + 56, right);
    write_slot(arena, node_offset + 64, 0);
    write_slot(arena, node_offset + 72, 0);
    node_id
}

fn aabb_hit(
    arena: &[i64],
    node_id: i64,
    ox: i64,
    oy: i64,
    oz: i64,
    dx: i64,
    dy: i64,
    dz: i64,
    limit_q: i64,
) -> bool {
    if node_id < 0 || node_id >= 16_400 {
        return false;
    }
    let node_offset = NODE_BASE + node_id * NODE_STRIDE;
    let low = [
        read_slot(arena, node_offset),
        read_slot(arena, node_offset + 8),
        read_slot(arena, node_offset + 16),
    ];
    let high = [
        read_slot(arena, node_offset + 24),
        read_slot(arena, node_offset + 32),
        read_slot(arena, node_offset + 40),
    ];
    let orig = [ox, oy, oz];
    let dir = [dx, dy, dz];
    let mut near_n = 0_i64;
    let mut near_d = 1_i64;
    let mut far_n = limit_q;
    let mut far_d = 4096_i64;
    let mut axis = 0_i64;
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
            if den < 0 {
                let tmp = a;
                a = -b;
                b = -tmp;
                den = -den;
            }
            if a * near_d > near_n * den {
                near_n = a;
                near_d = den;
            }
            if b * far_d < far_n * den {
                far_n = b;
                far_d = den;
            }
            if near_n * far_d > far_n * near_d {
                return false;
            }
        }
        axis += 1;
    }
    near_n * far_d <= far_n * near_d
}

fn triangle_hit(
    arena: &[i64],
    tri: i64,
    ox: i64,
    oy: i64,
    oz: i64,
    dx: i64,
    dy: i64,
    dz: i64,
    limit_q: i64,
) -> i64 {
    if tri < 0 || tri >= TRIANGLE_COUNT {
        return 0;
    }
    let base = tri * 9 * SLOT_BYTES;
    let ax = read_slot(arena, base);
    let ay = read_slot(arena, base + 8);
    let az = read_slot(arena, base + 16);
    let bx = read_slot(arena, base + 24);
    let by = read_slot(arena, base + 32);
    let bz = read_slot(arena, base + 40);
    let cx = read_slot(arena, base + 48);
    let cy = read_slot(arena, base + 56);
    let cz = read_slot(arena, base + 64);
    let e1x = bx - ax;
    let e1y = by - ay;
    let e1z = bz - az;
    let e2x = cx - ax;
    let e2y = cy - ay;
    let e2z = cz - az;
    let px = dy * e2z - dz * e2y;
    let py = dz * e2x - dx * e2z;
    let pz = dx * e2y - dy * e2x;
    let mut det = e1x * px + e1y * py + e1z * pz;
    if det == 0 {
        return 0;
    }
    let tx = ox - ax;
    let ty = oy - ay;
    let tz = oz - az;
    let mut un = tx * px + ty * py + tz * pz;
    let qx = ty * e1z - tz * e1y;
    let qy = tz * e1x - tx * e1z;
    let qz = tx * e1y - ty * e1x;
    let mut vn = dx * qx + dy * qy + dz * qz;
    let mut tn = e2x * qx + e2y * qy + e2z * qz;
    if det < 0 {
        det = -det;
        un = -un;
        vn = -vn;
        tn = -tn;
    }
    if un < 0 || vn < 0 || un + vn > det {
        return 0;
    }
    if tn <= 0 {
        return 0;
    }
    let tq = (tn * 4096) / det;
    if tq > 0 && tq < limit_q {
        return tq;
    }
    0
}

fn trace_leaf(
    arena: &[i64],
    node_id: i64,
    ox: i64,
    oy: i64,
    oz: i64,
    dx: i64,
    dy: i64,
    dz: i64,
    best: i64,
) -> i64 {
    let node_offset = NODE_BASE + node_id * NODE_STRIDE;
    let start = read_slot(arena, node_offset + 64);
    let count = read_slot(arena, node_offset + 72);
    let mut offset = 0_i64;
    let mut current_best = best;
    while offset < count {
        let tri = order_value(arena, start + offset);
        let hit = triangle_hit(arena, tri, ox, oy, oz, dx, dy, dz, current_best);
        if hit > 0 {
            current_best = hit;
        }
        offset += 1;
    }
    current_best
}

fn push_child(arena: &mut [i64], current_size: i64, child_id: i64) -> i64 {
    if current_size < 0 || current_size >= 62 || child_id < 0 {
        return current_size;
    }
    write_slot(arena, STACK_OFFSET + current_size * SLOT_BYTES, child_id);
    current_size + 1
}

fn trace_one(
    arena: &mut [i64],
    ox: i64,
    oy: i64,
    oz: i64,
    dx: i64,
    dy: i64,
    dz: i64,
) -> i64 {
    write_slot(arena, STACK_OFFSET, 0);
    let mut stack_size = 1_i64;
    let mut best = 1_099_511_627_776_i64;
    while stack_size > 0 {
        if stack_size > 64 {
            break;
        }
        stack_size -= 1;
        if stack_size < 0 || stack_size >= 64 {
            break;
        }
        let node_id = read_slot(arena, STACK_OFFSET + stack_size * SLOT_BYTES);
        if node_id < 0 || node_id >= 16_400 {
            continue;
        }
        if !aabb_hit(arena, node_id, ox, oy, oz, dx, dy, dz, best) {
            continue;
        }
        let node_offset = NODE_BASE + node_id * NODE_STRIDE;
        let left = read_slot(arena, node_offset + 48);
        if left < 0 {
            best = trace_leaf(arena, node_id, ox, oy, oz, dx, dy, dz, best);
        } else {
            let right = read_slot(arena, node_offset + 56);
            let after_right = push_child(arena, stack_size, right);
            stack_size = push_child(arena, after_right, left);
        }
    }
    if best < 1_099_511_627_776 {
        return best;
    }
    MISSING
}

fn trace_rays(arena: &mut [i64], ray_count: i64) -> i64 {
    let mut rng = 777_777_i64;
    let mut hits = 0_i64;
    let mut sum_t = 0_i64;
    let mut rolling = 0_i64;
    let mut index = 0_i64;
    while index < ray_count {
        rng = next_rand(rng);
        let ox = ((rng >> 8) & 65_535) - 32_768;
        rng = next_rand(rng);
        let oz = ((rng >> 8) & 65_535) - 32_768;
        rng = next_rand(rng);
        let oy = 16_384 + ((rng >> 16) & 255) * 16;
        rng = next_rand(rng);
        let mut dx = ((rng >> 4) & 1023) - 512;
        rng = next_rand(rng);
        let mut dz = ((rng >> 4) & 1023) - 512;
        rng = next_rand(rng);
        let dy = -768 - ((rng >> 12) & 255);
        if dx > -20 && dx < 20 { dx = 32; }
        if dz > -20 && dz < 20 { dz = 48; }
        let t = trace_one(arena, ox, oy, oz, dx, dy, dz);
        if t > 0 {
            hits += 1;
            sum_t += t;
            rolling = (rolling * 131 + t + 17) & 4_294_967_295;
        } else {
            rolling = (rolling * 131 + 3) & 4_294_967_295;
        }
        index += 1;
    }
    (rolling + hits * 7919 + (sum_t & 4_294_967_295)) & 4_294_967_295
}
mod raytrace_bvh_ext1;
use self::raytrace_bvh_ext1::main;
