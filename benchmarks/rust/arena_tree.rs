const TOTAL_BYTES: i64 = 16_000_576;
const GENERATION: i64 = 1;
const SHIFT: i64 = 32;
const VALUE_MULTIPLIER: i64 = 1_103_515_245;
const VALUE_ADDEND: i64 = 12_345;
const SEED_MULTIPLIER: i64 = 97;
const VALUE_MASK: i64 = 65_535;
const VALUES_OFFSET: i64 = 64;
const NODE_STRIDE: i64 = 24;
const INDEX_MASK: i64 = 4_294_967_295;
const NODE_COUNT: i64 = 500_000;
const META_ARRAY_OFFSET: i64 = 12_000_064;
const LIVE_OFFSET: i64 = 24;
const NEXT_GENERATION_OFFSET: i64 = 0;
const NEXT_INDEX_OFFSET: i64 = 8;
const FREE_HEAD_OFFSET: i64 = 16;
const STACK_OFFSET: i64 = 16_000_064;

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

fn token_for(index: i64) -> i64 {
    if index < 0 {
        return 0;
    }
    ((GENERATION & INDEX_MASK) << SHIFT) | index
}

fn child_token(index: i64, child_offset: i64, count: i64) -> i64 {
    let child_index = index * 2 + child_offset;
    if child_index < count {
        return token_for(child_index);
    }
    0
}

fn node_value(index: i64, seed: i64) -> i64 {
    (index * VALUE_MULTIPLIER + VALUE_ADDEND + seed * SEED_MULTIPLIER) & VALUE_MASK
}

fn store_node(arena: &mut [i64], slot_index: i64, template_index: i64, count: i64, seed: i64) {
    let left_token = child_token(template_index, 1, count);
    let right_token = child_token(template_index, 2, count);
    let node_data = node_value(template_index, seed);
    let node_offset = VALUES_OFFSET + slot_index * NODE_STRIDE;
    write_slot(arena, node_offset, left_token);
    write_slot(arena, node_offset + 8, right_token);
    write_slot(arena, node_offset + 16, node_data);
}

fn arena_alloc(arena: &mut [i64], node_index: i64, count: i64, seed: i64) -> i64 {
    let free_head = read_slot(arena, FREE_HEAD_OFFSET);
    let slot_index;
    if free_head >= 0 {
        slot_index = free_head;
        let link_offset = META_ARRAY_OFFSET + slot_index * 8;
        let encoded_link = read_slot(arena, link_offset);
        let next_free = 0 - encoded_link - 1;
        write_slot(arena, FREE_HEAD_OFFSET, next_free);
    } else {
        slot_index = read_slot(arena, NEXT_INDEX_OFFSET);
        if slot_index >= count {
            return 0;
        }
        write_slot(arena, NEXT_INDEX_OFFSET, slot_index + 1);
    }
    let old_generation = read_slot(arena, NEXT_GENERATION_OFFSET);
    let generation = old_generation + 1;
    write_slot(arena, NEXT_GENERATION_OFFSET, generation);
    store_node(arena, slot_index, node_index, count, seed);
    let stamp_offset = META_ARRAY_OFFSET + slot_index * 8;
    write_slot(arena, stamp_offset, generation);
    let old_live = read_slot(arena, LIVE_OFFSET);
    write_slot(arena, LIVE_OFFSET, old_live + 1);
    ((generation & INDEX_MASK) << SHIFT) | slot_index
}

fn slot_for_token(arena: &[i64], token: i64) -> i64 {
    if token <= 0 {
        return -1;
    }
    let index = token & INDEX_MASK;
    let generation = (token >> SHIFT) & INDEX_MASK;
    if generation <= 0 || index < 0 || index >= NODE_COUNT {
        return -1;
    }
    let stamp_offset = META_ARRAY_OFFSET + index * 8;
    let stamp = read_slot(arena, stamp_offset);
    if stamp != generation {
        return -1;
    }
    index
}

fn token_value(arena: &[i64], token: i64) -> i64 {
    let index = slot_for_token(arena, token);
    if index < 0 {
        return 0;
    }
    let node_offset = VALUES_OFFSET + index * NODE_STRIDE;
    read_slot(arena, node_offset + 16)
}

fn token_left(arena: &[i64], token: i64) -> i64 {
    let index = slot_for_token(arena, token);
    if index < 0 {
        return 0;
    }
    let node_offset = VALUES_OFFSET + index * NODE_STRIDE;
    read_slot(arena, node_offset)
}

fn token_right(arena: &[i64], token: i64) -> i64 {
    let index = slot_for_token(arena, token);
    if index < 0 {
        return 0;
    }
    let node_offset = VALUES_OFFSET + index * NODE_STRIDE;
    read_slot(arena, node_offset + 8)
}

fn arena_remove(arena: &mut [i64], handle_token: i64) -> i64 {
    if handle_token <= 0 {
        return 0;
    }
    let index = handle_token & INDEX_MASK;
    let generation = (handle_token >> SHIFT) & INDEX_MASK;
    if generation <= 0 || index < 0 || index >= NODE_COUNT {
        return 0;
    }
    let stamp_offset = META_ARRAY_OFFSET + index * 8;
    let stamp = read_slot(arena, stamp_offset);
    if stamp != generation {
        return 0;
    }
    let old_free = read_slot(arena, FREE_HEAD_OFFSET);
    let encoded_link = 0 - old_free - 1;
    write_slot(arena, stamp_offset, encoded_link);
    write_slot(arena, FREE_HEAD_OFFSET, index);
    let old_live = read_slot(arena, LIVE_OFFSET);
    write_slot(arena, LIVE_OFFSET, old_live - 1);
    1
}

fn reset_arena(arena: &mut [i64]) {
    write_slot(arena, NEXT_GENERATION_OFFSET, 0);
    write_slot(arena, NEXT_INDEX_OFFSET, 0);
    write_slot(arena, FREE_HEAD_OFFSET, -1);
    write_slot(arena, LIVE_OFFSET, 0);
}

fn traverse(arena: &mut [i64], root: i64) -> i64 {
    let mut sp = 0_i64;
    write_slot(arena, STACK_OFFSET, root);
    sp += 1;
    let mut acc = 0_i64;
    let mut visited = 0_i64;
    while sp > 0 {
        sp -= 1;
        let token = read_slot(arena, STACK_OFFSET + sp * 8);
        if token != 0 {
            let current_value = token_value(arena, token);
            let left_token = token_left(arena, token);
            let right_token = token_right(arena, token);
            acc = (acc * VALUE_MULTIPLIER + current_value + VALUE_ADDEND) & INDEX_MASK;
            visited += 1;
            if left_token != 0 {
                write_slot(arena, STACK_OFFSET + sp * 8, left_token);
                sp += 1;
            }
            if right_token != 0 {
                write_slot(arena, STACK_OFFSET + sp * 8, right_token);
                sp += 1;
            }
        }
    }
    (acc + visited) & INDEX_MASK
}

fn remove_periodic(arena: &mut [i64]) -> i64 {
    let mut removed = 0_i64;
    let mut index = 0_i64;
    while index < NODE_COUNT {
        if index - (index / 7) * 7 == 0 {
            let handle_token = token_for(index);
            let remove_status = arena_remove(arena, handle_token);
            if remove_status != 0 {
                removed += 1;
            }
        }
        index += 1;
    }
    removed
}

fn main() {
    let mut arena: Vec<i64> = vec![0; (TOTAL_BYTES / 8) as usize];
    let mut checksum = 0_i64;
    let mut round = 0_i64;
    while round < 4 {
        reset_arena(&mut arena);
        let mut index = 0_i64;
        let mut root = 0_i64;
        while index < NODE_COUNT {
            let token = arena_alloc(&mut arena, index, NODE_COUNT, round);
            if index == 0 {
                root = token;
            }
            index += 1;
        }
        let sum = traverse(&mut arena, root);
        let removed = remove_periodic(&mut arena);
        let live_after_remove = read_slot(&arena, LIVE_OFFSET);
        let mut extra = 0_i64;
        let mut added = 0_i64;
        while added < 10_000 {
            let token = arena_alloc(&mut arena, added + 1, NODE_COUNT, round + 7);
            extra = (extra + (token & 1_048_575)) & INDEX_MASK;
            added += 1;
        }
        let live_after_add = read_slot(&arena, LIVE_OFFSET);
        checksum = (checksum * 31
            + sum
            + removed * 3
            + live_after_remove
            + extra
            + live_after_add)
            & INDEX_MASK;
        round += 1;
    }
    println!("{}", checksum);
}
