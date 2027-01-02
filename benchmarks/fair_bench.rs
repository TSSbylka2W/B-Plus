use std::hint::black_box;
use std::time::Instant;

const ARENA_BYTES: usize = 16 * 1024 * 1024;
const SLOT_BYTES: usize = 8;
const VALUE_MOD: u64 = 1_000_000;
const CHECKSUM_MOD: i64 = 1_000_000_007;
const CHECKSUM_MUL: i64 = 31;
const RANGE_SPAN: i64 = 2001;
const RANGE_HALF: i64 = 1000;
const FNV_OFFSET: u64 = 14_695_981_039_346_656_037;
const FNV_PRIME: u64 = 1_099_511_628_211;
const MURMUR_MUL: u64 = 5;
const MURMUR_ADD: u64 = 0x52dc_e729;
const MATRIX_F32_SIDE: usize = 64;
const MATRIX_F64_SIDE: usize = 32;
const MATRIX_I32_SIDE: usize = 64;
const MATRIX_FILL_MOD: i64 = 7;
const MATRIX_FILL_MUL: i64 = 3;
const MATRIX_SCALE_F32: f64 = 0.00001;
const MATRIX_SCALE_F64: f64 = 0.00001;
const MATRIX_SCALE_I32: i64 = 1;
const BODY_COUNT: usize = 4;
const BODY_SOFTENING: f64 = 0.01;
const BODY_DT: f64 = 0.00001;
const BODY_SCALE: f64 = 1_000_000.0;
const GRID_SIDE: usize = 64;
const GRID_NODES: usize = GRID_SIDE * GRID_SIDE;
const GRID_MASK: usize = GRID_SIDE - 1;
const GRID_SHIFT: usize = 6;
const GRID_BLOCK_MOD: usize = 5;
const GRID_ROW_MUL: usize = 13;
const GRID_COL_MUL: usize = 7;
const HASH_TABLE_BITS: usize = 16;
const HASH_TABLE_SIZE: usize = 1 << HASH_TABLE_BITS;
const HASH_TABLE_MASK: usize = HASH_TABLE_SIZE - 1;
const HASH_MUL: u64 = 2_654_435_761;
const HASH_QUERY_MOD: u64 = 1_000_000_000;
const CSV_MUL: u64 = 13;
const CSV_MOD: u64 = 16;
const CSV_COMMA: u8 = 44;
const CSV_NEWLINE: u8 = 10;
const CSV_QUOTE: u8 = 34;
const CSV_LETTER_BASE: u8 = 97;
const CSV_LETTER_SPAN: u64 = 26;
const SUB_PATTERN_LEN: usize = 4;
const SUB_STEP: usize = 1024;
const SUB_BYTE_A: u8 = 65;
const SUB_BYTE_B: u8 = 66;
const SUB_BYTE_C: u8 = 67;
const SUB_BYTE_D: u8 = 68;
const SUB_FILL_BYTE: u8 = 120;

fn arg_i64(position: usize, fallback: i64) -> i64 {
    std::env::args()
        .nth(position)
        .and_then(|text| text.parse::<i64>().ok())
        .unwrap_or(fallback)
}

fn arg_u64(position: usize, fallback: u64) -> u64 {
    std::env::args()
        .nth(position)
        .and_then(|text| text.parse::<u64>().ok())
        .unwrap_or(fallback)
}

fn clamp_usize(value: i64, low: usize, high: usize) -> usize {
    if value <= low as i64 {
        low
    } else if value as usize > high {
        high
    } else {
        value as usize
    }
}

fn read_slot(arena: &[u8], index: usize) -> i64 {
    let offset = index * SLOT_BYTES;
    let bytes = [
        arena[offset],
        arena[offset + 1],
        arena[offset + 2],
        arena[offset + 3],
        arena[offset + 4],
        arena[offset + 5],
        arena[offset + 6],
        arena[offset + 7],
    ];
    i64::from_le_bytes(bytes)
}

fn write_slot(arena: &mut [u8], index: usize, value: i64) {
    let offset = index * SLOT_BYTES;
    let bytes = value.to_le_bytes();
    arena[offset] = bytes[0];
    arena[offset + 1] = bytes[1];
    arena[offset + 2] = bytes[2];
    arena[offset + 3] = bytes[3];
    arena[offset + 4] = bytes[4];
    arena[offset + 5] = bytes[5];
    arena[offset + 6] = bytes[6];
    arena[offset + 7] = bytes[7];
}

fn xorshift_next(state: u64) -> u64 {
    let mut value = state;
    value ^= value << 13;
    value ^= value >> 7;
    value ^= value << 17;
    value
}

fn run_linear_scan(
    arena: &mut [u8],
    slots: usize,
    passes: usize,
    seed: u64,
) -> i64 {
    let mut state = seed;
    let mut index = 0usize;
    while index < slots {
        state = xorshift_next(state);
        let value = (state % VALUE_MOD) as i64;
        write_slot(arena, index, value);
        index += 1;
    }
    let mut total: u64 = 0;
    let mut pass = 0usize;
    while pass < passes {
        let mut offset = 0usize;
        while offset < slots {
            let value = read_slot(arena, offset) as u64;
            total = total.wrapping_add(value);
            offset += 1;
        }
        pass += 1;
    }
    total as i64
}

fn run_kadane(seed: u64, count: usize) -> i64 {
    let mut state = seed;
    let mut index = 0usize;
    let mut current: i64 = 0;
    let mut best: i64 = -1_000_000_000;
    while index < count {
        state = xorshift_next(state);
        let sample = (state % RANGE_SPAN as u64) as i64 - RANGE_HALF;
        if current > 0 {
            current += sample;
        } else {
            current = sample;
        }
        if current > best {
            best = current;
        }
        index += 1;
    }
    best
}

fn quicksort_range(arena: &mut [u8], low: i64, high: i64) {
    if low >= high {
        return;
    }
    let pivot = read_slot(arena, low as usize);
    let mut left = low;
    let mut right = high;
    while left <= right {
        while read_slot(arena, left as usize) < pivot {
            left += 1;
        }
        while read_slot(arena, right as usize) > pivot {
            right -= 1;
        }
        if left <= right {
            let left_value = read_slot(arena, left as usize);
            let right_value = read_slot(arena, right as usize);
            write_slot(arena, left as usize, right_value);
            write_slot(arena, right as usize, left_value);
            left += 1;
            right -= 1;
        }
    }
    quicksort_range(arena, low, right);
    quicksort_range(arena, left, high);
}

fn run_sort(arena: &mut [u8], sort_count: usize, seed: u64) -> i64 {
    let mut state = seed;
    let mut index = 0usize;
    while index < sort_count {
        state = xorshift_next(state);
        let value = (state % VALUE_MOD) as i64;
        write_slot(arena, index, value);
        index += 1;
    }
    quicksort_range(arena, 0, sort_count as i64 - 1);
    let mut checksum: i64 = 0;
    index = 0;
    while index < sort_count {
        let value = read_slot(arena, index);
        checksum = (checksum * CHECKSUM_MUL + value) % CHECKSUM_MOD;
        index += 1;
    }
    checksum
}

fn run_binary_search(
    arena: &mut [u8],
    slots: usize,
    queries: usize,
    seed: u64,
) -> i64 {
    let offset_base = (seed % 5) as i64;
    let mut index = 0usize;
    while index < slots {
        let value = index as i64 * 3 + offset_base;
        write_slot(arena, index, value);
        index += 1;
    }
    let mut state = seed ^ 0x9e37_79b9_7f4a_7c15;
    let mut found_count: u64 = 0;
    let mut found_sum: u64 = 0;
    let mut query = 0usize;
    let bound = (slots as i64) * 3 + 8;
    while query < queries {
        state = xorshift_next(state);
        let target = (state % bound as u64) as i64;
        let mut low: i64 = 0;
        let mut high: i64 = slots as i64 - 1;
        let mut found: i64 = -1;
        while low <= high {
            let middle = (low + (high - low) / 2) as usize;
            let current = read_slot(arena, middle);
            if current == target {
                found = middle as i64;
                low = slots as i64;
            } else if current < target {
                low = middle as i64 + 1;
            } else {
                high = middle as i64 - 1;
            }
        }
        if found >= 0 {
            found_count = found_count.wrapping_add(1);
            found_sum = found_sum.wrapping_add(found as u64);
        }
        query += 1;
    }
    (found_sum ^ found_count.wrapping_mul(1_000_003)) as i64
}

fn run_sieve(arena: &mut [u8], limit: usize) -> i64 {
    let mut clear_index = 0usize;
    let bound = limit + 1;
    while clear_index <= limit {
        arena[clear_index] = 0;
        clear_index += 1;
    }
    let mut candidate = 2usize;
    while candidate * candidate <= limit {
        if arena[candidate] == 0 {
            let mut multiple = candidate * candidate;
            while multiple <= limit {
                arena[multiple] = 1;
                multiple += candidate;
            }
        }
        candidate += 1;
    }
    let mut count: u64 = 0;
    let mut prime_sum: u64 = 0;
    let mut value = 2usize;
    while value <= limit {
        if arena[value] == 0 {
            count = count.wrapping_add(1);
            prime_sum = (prime_sum + value as u64) % 1_000_000_007;
        }
        value += 1;
    }
    let _ = bound;
    (prime_sum.wrapping_mul(1_000_000).wrapping_add(count)) as i64
}

fn run_csv_scan(
    arena: &mut [u8],
    buffer_bytes: usize,
    passes: usize,
    seed: u64,
) -> i64 {
    let seed_byte = seed & 255;
    let mut index = 0usize;
    while index < buffer_bytes {
        let selector = (index as u64 * CSV_MUL + seed_byte) % CSV_MOD;
        let byte_value = if selector == 0 {
            CSV_COMMA
        } else if selector == 1 {
            CSV_NEWLINE
        } else if selector == 2 {
            CSV_QUOTE
        } else {
            CSV_LETTER_BASE + (selector as u8 % CSV_LETTER_SPAN as u8)
        };
        arena[index] = byte_value;
        index += 1;
    }
    let mut commas: u64 = 0;
    let mut newlines: u64 = 0;
    let mut quotes: u64 = 0;
    let mut pass = 0usize;
    while pass < passes {
        let mut offset = 0usize;
        while offset < buffer_bytes {
            let byte_value = arena[offset];
            if byte_value == CSV_COMMA {
                commas = commas.wrapping_add(1);
            } else if byte_value == CSV_NEWLINE {
                newlines = newlines.wrapping_add(1);
            } else if byte_value == CSV_QUOTE {
                quotes = quotes.wrapping_add(1);
            }
            offset += 1;
        }
        pass += 1;
    }
    commas
        .wrapping_add(newlines.wrapping_mul(1_000_003))
        .wrapping_add(quotes.wrapping_mul(1_000_000_007)) as i64
}

fn run_substring_scan(
    arena: &mut [u8],
    buffer_bytes: usize,
    passes: usize,
    seed: u64,
) -> i64 {
    let mut index = 0usize;
    while index < buffer_bytes {
        arena[index] = SUB_FILL_BYTE;
        index += 1;
    }
    let mut position = 0usize;
    while position + SUB_PATTERN_LEN <= buffer_bytes {
        arena[position] = SUB_BYTE_A ^ ((seed & 0) as u8);
        arena[position + 1] = SUB_BYTE_B;
        arena[position + 2] = SUB_BYTE_C;
        arena[position + 3] = SUB_BYTE_D;
        position += SUB_STEP;
    }
    let mut matches: u64 = 0;
    let mut pass = 0usize;
    while pass < passes {
        let mut state: u8 = 0;
        let mut offset = 0usize;
        while offset < buffer_bytes {
            let byte_value = arena[offset];
            if byte_value == SUB_BYTE_A {
                state = 1;
            } else if byte_value == SUB_BYTE_B && state == 1 {
                state = 2;
            } else if byte_value == SUB_BYTE_C && state == 2 {
                state = 3;
            } else if byte_value == SUB_BYTE_D && state == 3 {
                matches = matches.wrapping_add(1);
                state = 0;
            } else {
                state = 0;
            }
            offset += 1;
        }
        pass += 1;
    }
    matches as i64
}

fn run_fnv1a(
    arena: &mut [u8],
    buffer_bytes: usize,
    passes: usize,
    seed: u64,
) -> i64 {
    let seed_byte = seed & 255;
    let mut index = 0usize;
    while index < buffer_bytes {
        arena[index] = ((index as u64 * 29 + seed_byte) % 256) as u8;
        index += 1;
    }
    let mut hash_value = FNV_OFFSET;
    let mut pass = 0usize;
    while pass < passes {
        let mut offset = 0usize;
        while offset < buffer_bytes {
            let byte_value = arena[offset] as u64;
            hash_value ^= byte_value;
            hash_value = hash_value.wrapping_mul(FNV_PRIME);
            offset += 1;
        }
        pass += 1;
    }
    hash_value as i64
}

fn run_murmur_mix(
    arena: &mut [u8],
    buffer_bytes: usize,
    passes: usize,
    seed: u64,
) -> i64 {
    let seed_byte = seed & 255;
    let mut index = 0usize;
    while index < buffer_bytes {
        arena[index] = ((index as u64 * 31 + seed_byte) % 251) as u8;
        index += 1;
    }
    let slot_count = buffer_bytes / SLOT_BYTES;
    let mut hash_value = seed ^ 0xdead_beef_cafe_babe;
    let mut pass = 0usize;
    while pass < passes {
        let mut offset = 0usize;
        while offset < slot_count {
            let word = read_slot(arena, offset) as u64;
            hash_value ^= word;
            hash_value = (hash_value << 27) | (hash_value >> 37);
            hash_value = hash_value.wrapping_mul(MURMUR_MUL).wrapping_add(MURMUR_ADD);
            offset += 1;
        }
        pass += 1;
    }
    hash_value as i64
}

fn run_matmul_f32(seed: i64, rounds: usize) -> i64 {
    let cells = MATRIX_F32_SIDE * MATRIX_F32_SIDE;
    let mut left = [0.0f32; 4096];
    let mut right = [0.0f32; 4096];
    let mut output = [0.0f32; 4096];
    let seed_value = seed % MATRIX_FILL_MOD;
    let mut index = 0usize;
    while index < cells {
        let value = ((index as i64 * MATRIX_FILL_MUL + seed_value) % MATRIX_FILL_MOD) as f32;
        left[index] = value;
        right[index] = value + 1.0;
        output[index] = 0.0;
        index += 1;
    }
    let mut total: f64 = 0.0;
    let mut round = 0usize;
    while round < rounds {
        let mut row = 0usize;
        while row < MATRIX_F32_SIDE {
            let mut column = 0usize;
            while column < MATRIX_F32_SIDE {
                let mut cell_sum: f32 = 0.0;
                let mut inner = 0usize;
                while inner < MATRIX_F32_SIDE {
                    let left_value = left[row * MATRIX_F32_SIDE + inner];
                    let right_value = right[inner * MATRIX_F32_SIDE + column];
                    cell_sum += left_value * right_value;
                    inner += 1;
                }
                output[row * MATRIX_F32_SIDE + column] = cell_sum;
                column += 1;
            }
            row += 1;
        }
        index = 0;
        while index < cells {
            total += output[index] as f64;
            left[index] += 1.0;
            index += 1;
        }
        round += 1;
    }
    (total * MATRIX_SCALE_F32) as i64
}

fn run_matmul_f64(seed: i64, rounds: usize) -> i64 {
    let cells = MATRIX_F64_SIDE * MATRIX_F64_SIDE;
    let mut left = [0.0f64; 1024];
    let mut right = [0.0f64; 1024];
    let mut output = [0.0f64; 1024];
    let seed_value = seed % MATRIX_FILL_MOD;
    let mut index = 0usize;
    while index < cells {
        let value = ((index as i64 * MATRIX_FILL_MUL + seed_value) % MATRIX_FILL_MOD) as f64;
        left[index] = value;
        right[index] = value + 1.0;
        output[index] = 0.0;
        index += 1;
    }
    let mut total: f64 = 0.0;
    let mut round = 0usize;
    while round < rounds {
        let mut row = 0usize;
        while row < MATRIX_F64_SIDE {
            let mut column = 0usize;
            while column < MATRIX_F64_SIDE {
                let mut cell_sum: f64 = 0.0;
                let mut inner = 0usize;
                while inner < MATRIX_F64_SIDE {
                    let left_value = left[row * MATRIX_F64_SIDE + inner];
                    let right_value = right[inner * MATRIX_F64_SIDE + column];
                    cell_sum += left_value * right_value;
                    inner += 1;
                }
                output[row * MATRIX_F64_SIDE + column] = cell_sum;
                column += 1;
            }
            row += 1;
        }
        index = 0;
        while index < cells {
            total += output[index];
            left[index] += 1.0;
            index += 1;
        }
        round += 1;
    }
    (total * MATRIX_SCALE_F64) as i64
}

fn run_matmul_i32(seed: i64, rounds: usize) -> i64 {
    let cells = MATRIX_I32_SIDE * MATRIX_I32_SIDE;
    let mut left = [0i32; 4096];
    let mut right = [0i32; 4096];
    let mut output = [0i32; 4096];
    let seed_value = (seed % MATRIX_FILL_MOD) as i32;
    let mut index = 0usize;
    while index < cells {
        let value = ((index as i64 * MATRIX_FILL_MUL + seed_value as i64) % MATRIX_FILL_MOD) as i32;
        left[index] = value;
        right[index] = value + 1;
        output[index] = 0;
        index += 1;
    }
    let mut checksum: i64 = 0;
    let mut round = 0usize;
    while round < rounds {
        let mut row = 0usize;
        while row < MATRIX_I32_SIDE {
            let mut column = 0usize;
            while column < MATRIX_I32_SIDE {
                let mut cell_sum: i32 = 0;
                let mut inner = 0usize;
                while inner < MATRIX_I32_SIDE {
                    let left_value = left[row * MATRIX_I32_SIDE + inner];
                    let right_value = right[inner * MATRIX_I32_SIDE + column];
                    cell_sum = cell_sum.wrapping_add(left_value.wrapping_mul(right_value));
                    inner += 1;
                }
                output[row * MATRIX_I32_SIDE + column] = cell_sum;
                column += 1;
            }
            row += 1;
        }
        index = 0;
        while index < cells {
            checksum = checksum.wrapping_add(output[index] as i64 * MATRIX_SCALE_I32);
            left[index] = left[index].wrapping_add(1);
            index += 1;
        }
        round += 1;
    }
    checksum
}

fn run_nbody(seed: i64, steps: usize) -> i64 {
    let seed_value = seed as f64 * 0.001;
    let mut pos_x = [1.0 + seed_value, -2.0, 3.5, 0.5];
    let mut pos_y = [0.5, 2.0 + seed_value, -1.5, -3.0];
    let mut vel_x = [0.0f64; BODY_COUNT];
    let mut vel_y = [0.0f64; BODY_COUNT];
    let masses = [1.0, 0.8, 1.2, 0.6];
    let mut step = 0usize;
    while step < steps {
        let mut body = 0usize;
        while body < BODY_COUNT {
            let mut force_x = 0.0f64;
            let mut force_y = 0.0f64;
            let mut other = 0usize;
            while other < BODY_COUNT {
                if other != body {
                    let dx = pos_x[other] - pos_x[body];
                    let dy = pos_y[other] - pos_y[body];
                    let distance_sq = dx * dx + dy * dy + BODY_SOFTENING;
                    let factor = masses[other] / distance_sq;
                    force_x += dx * factor;
                    force_y += dy * factor;
                }
                other += 1;
            }
            vel_x[body] += force_x * BODY_DT;
            vel_y[body] += force_y * BODY_DT;
            body += 1;
        }
        body = 0;
        while body < BODY_COUNT {
            pos_x[body] += vel_x[body] * BODY_DT;
            pos_y[body] += vel_y[body] * BODY_DT;
            body += 1;
        }
        step += 1;
    }
    let mut total: f64 = 0.0;
    let mut index = 0usize;
    while index < BODY_COUNT {
        total += pos_x[index] + pos_y[index] + vel_x[index] + vel_y[index];
        index += 1;
    }
    (total * BODY_SCALE) as i64
}

fn run_graph_bfs(arena: &mut [u8], seed: u64) -> i64 {
    let mut index = 0usize;
    while index < GRID_NODES {
        arena[index] = 0;
        index += 1;
    }
    let queue_base = GRID_NODES / SLOT_BYTES + 512;
    let seed_byte = (seed & 255) as usize;
    let mut head = 0usize;
    write_slot(arena, queue_base, 0);
    let mut tail = 1usize;
    arena[0] = 1;
    let target_node = GRID_NODES - 1;
    while head < tail {
        let node = read_slot(arena, queue_base + head) as usize;
        head += 1;
        let distance = arena[node] as i64;
        let row = node >> GRID_SHIFT;
        let column = node & GRID_MASK;
        let mut direction = 0usize;
        while direction < 4 {
            let neighbor_result: i64;
            if direction == 0 {
                if row > 0 {
                    neighbor_result = (node - GRID_SIDE) as i64;
                } else {
                    neighbor_result = -1;
                }
            } else if direction == 1 {
                if row + 1 < GRID_SIDE {
                    neighbor_result = (node + GRID_SIDE) as i64;
                } else {
                    neighbor_result = -1;
                }
            } else if direction == 2 {
                if column > 0 {
                    neighbor_result = (node - 1) as i64;
                } else {
                    neighbor_result = -1;
                }
            } else {
                if column + 1 < GRID_SIDE {
                    neighbor_result = (node + 1) as i64;
                } else {
                    neighbor_result = -1;
                }
            }
            if neighbor_result >= 0 {
                let neighbor = neighbor_result as usize;
                let neighbor_row = neighbor >> GRID_SHIFT;
                let neighbor_column = neighbor & GRID_MASK;
                let blocked =
                    ((neighbor_row * GRID_ROW_MUL + neighbor_column * GRID_COL_MUL + seed_byte)
                        % GRID_BLOCK_MOD) == 0;
                if arena[neighbor] == 0 && !blocked {
                    arena[neighbor] = (distance + 1) as u8;
                    write_slot(arena, queue_base + tail, neighbor as i64);
                    tail += 1;
                }
            }
            direction += 1;
        }
    }
    let mut visited_count: i64 = 0;
    let mut distance_sum: u64 = 0;
    index = 0;
    while index < GRID_NODES {
        if arena[index] != 0 {
            visited_count += 1;
            distance_sum = distance_sum.wrapping_add(arena[index] as u64);
        }
        index += 1;
    }
    let reachable = if arena[target_node] != 0 { 1i64 } else { 0i64 };
    (distance_sum as i64).wrapping_add(visited_count * 1_000_003 + reachable * 7)
}

fn run_open_hash(arena: &mut [u8], seed: u64, items: usize, lookups: usize) -> i64 {
    let mut index = 0usize;
    while index < HASH_TABLE_SIZE {
        write_slot(arena, index, -1);
        index += 1;
    }
    let mut state = seed;
    let mut inserted = 0usize;
    let mut insert_probes: u64 = 0;
    while inserted < items {
        state = xorshift_next(state);
        let key = (state % HASH_QUERY_MOD) as i64;
        let mut slot = ((key as u64).wrapping_mul(HASH_MUL) as usize) & HASH_TABLE_MASK;
        while read_slot(arena, slot) != -1 && read_slot(arena, slot) != key {
            slot = (slot + 1) & HASH_TABLE_MASK;
            insert_probes = insert_probes.wrapping_add(1);
        }
        if read_slot(arena, slot) == -1 {
            write_slot(arena, slot, key);
        }
        inserted += 1;
    }
    let mut found: u64 = 0;
    let mut lookup_probes: u64 = 0;
    let mut query = 0usize;
    while query < lookups {
        state = xorshift_next(state);
        let key = (state % HASH_QUERY_MOD) as i64;
        let mut slot = ((key as u64).wrapping_mul(HASH_MUL) as usize) & HASH_TABLE_MASK;
        let mut probes = 0usize;
        while read_slot(arena, slot) != -1 {
            if read_slot(arena, slot) == key {
                found = found.wrapping_add(1);
                break;
            }
            slot = (slot + 1) & HASH_TABLE_MASK;
            probes += 1;
            if probes >= HASH_TABLE_SIZE {
                break;
            }
        }
        lookup_probes = lookup_probes.wrapping_add(probes as u64);
        query += 1;
    }
    (found.wrapping_mul(1_000_003).wrapping_add(insert_probes.wrapping_add(lookup_probes))) as i64
}

fn run_one(name: &str, checksum: i64, start: Instant) {
    let elapsed = start.elapsed().as_millis() as i64;
    println!("{} | {} | {}", name, checksum, elapsed);
}

fn main() {
    let seed = black_box(arg_u64(1, 12345));
    let sort_count = clamp_usize(arg_i64(2, 2_000_000), 1, ARENA_BYTES / SLOT_BYTES);
    let query_count = clamp_usize(arg_i64(3, 5_000_000), 1, 50_000_000);
    let sieve_limit = clamp_usize(arg_i64(4, 4_000_000), 2, ARENA_BYTES - 1);
    let buffer_bytes = clamp_usize(arg_i64(5, 1_048_576), 4096, ARENA_BYTES / 2);
    let passes = clamp_usize(arg_i64(6, 128), 1, 4096);
    let matmul_rounds = clamp_usize(arg_i64(7, 16), 1, 32);
    let stream_iterations = clamp_usize(arg_i64(8, 20_000_000), 1, 500_000_000);
    let nbody_steps = clamp_usize(arg_i64(9, 200_000), 1, 5_000_000);
    let hash_items = clamp_usize(arg_i64(10, 32_768), 1, HASH_TABLE_SIZE / 2);
    let hash_lookups = clamp_usize(arg_i64(11, 2_000_000), 1, 100_000_000);
    let linear_slots = buffer_bytes / SLOT_BYTES;

    let mut arena: Vec<u8> = vec![0u8; ARENA_BYTES];
    let arena_bytes = black_box(ARENA_BYTES);
    let slots_runtime = black_box(linear_slots);
    let passes_runtime = black_box(passes);
    let sort_runtime = black_box(sort_count);
    let query_runtime = black_box(query_count);
    let sieve_runtime = black_box(sieve_limit);
    let buffer_runtime = black_box(buffer_bytes);
    let stream_runtime = black_box(stream_iterations);
    let nbody_runtime = black_box(nbody_steps);
    let hash_items_runtime = black_box(hash_items);
    let hash_lookups_runtime = black_box(hash_lookups);
    let seed_runtime = black_box(seed);
    let rounds_runtime = black_box(matmul_rounds);
    let _ = arena_bytes;

    println!("Название теста | Контрольная сумма | Время (мс)");

    let timer = Instant::now();
    let checksum = black_box(run_linear_scan(
        black_box(arena.as_mut_slice()),
        slots_runtime,
        passes_runtime,
        seed_runtime,
    ));
    run_one("linear_scan", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_kadane(seed_runtime, stream_runtime));
    run_one("kadane_max_subarray", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_sort(
        black_box(arena.as_mut_slice()),
        sort_runtime,
        seed_runtime,
    ));
    run_one("sort_quicksort", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_binary_search(
        black_box(arena.as_mut_slice()),
        sort_runtime,
        query_runtime,
        seed_runtime,
    ));
    run_one("binary_search", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_sieve(
        black_box(arena.as_mut_slice()),
        sieve_runtime,
    ));
    run_one("sieve_eratosthenes", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_csv_scan(
        black_box(arena.as_mut_slice()),
        buffer_runtime,
        passes_runtime,
        seed_runtime,
    ));
    run_one("csv_scan", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_substring_scan(
        black_box(arena.as_mut_slice()),
        buffer_runtime,
        passes_runtime,
        seed_runtime,
    ));
    run_one("substring_scan", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_fnv1a(
        black_box(arena.as_mut_slice()),
        buffer_runtime,
        passes_runtime,
        seed_runtime,
    ));
    run_one("fnv1a_hash", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_murmur_mix(
        black_box(arena.as_mut_slice()),
        buffer_runtime,
        passes_runtime,
        seed_runtime,
    ));
    run_one("murmur_mix", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_matmul_f32(seed_runtime as i64, rounds_runtime));
    run_one("matmul_f32", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_matmul_f64(seed_runtime as i64, rounds_runtime));
    run_one("matmul_f64", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_matmul_i32(seed_runtime as i64, rounds_runtime));
    run_one("matmul_i32", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_nbody(seed_runtime as i64, nbody_runtime));
    run_one("nbody_recurrence", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_graph_bfs(
        black_box(arena.as_mut_slice()),
        seed_runtime,
    ));
    run_one("graph_bfs", checksum, timer);

    let timer = Instant::now();
    let checksum = black_box(run_open_hash(
        black_box(arena.as_mut_slice()),
        seed_runtime,
        hash_items_runtime,
        hash_lookups_runtime,
    ));
    run_one("open_hash_table", checksum, timer);
}
