#[derive(Clone, Copy)]
struct Node {
    left: i64,
    right: i64,
    value: i64,
}

struct Handle {
    index: i64,
    generation: i64,
}

struct Arena {
    values: Vec<Node>,
    stamps: Vec<i64>,
    links: Vec<i64>,
    capacity: i64,
    next_generation: i64,
    next_index: i64,
    free_head: i64,
    live: i64,
}

fn empty_node() -> Node {
    Node {
        left: 0,
        right: 0,
        value: 0,
    }
}

fn handle_new(token: i64) -> Handle {
    Handle {
        index: token & 0xffff_ffff,
        generation: token >> 32,
    }
}

fn arena_new(capacity: i64) -> Arena {
    let size = capacity as usize;
    Arena {
        values: vec![empty_node(); size],
        stamps: vec![0; size],
        links: vec![0; size],
        capacity,
        next_generation: 0,
        next_index: 0,
        free_head: -1,
        live: 0,
    }
}

fn arena_alloc(arena: &mut Arena, value: Node) -> i64 {
    let mut index = arena.free_head;
    if index >= 0 {
        arena.free_head = arena.links[index as usize];
    } else {
        index = arena.next_index;
        if index >= arena.capacity {
            return 0;
        }
        arena.next_index = index + 1;
    }
    let generation = arena.next_generation + 1;
    arena.next_generation = generation;
    arena.values[index as usize] = value;
    arena.stamps[index as usize] = generation;
    arena.live += 1;
    generation.wrapping_shl(32) | index
}

fn arena_get_or(arena: &Arena, handle: Handle, fallback: Node) -> Node {
    if handle.generation <= 0
        || handle.index < 0
        || handle.index >= arena.capacity
        || arena.stamps[handle.index as usize] != handle.generation
    {
        return fallback;
    }
    arena.values[handle.index as usize]
}

fn arena_remove(arena: &mut Arena, handle: Handle) -> bool {
    if handle.generation <= 0
        || handle.index < 0
        || handle.index >= arena.capacity
        || arena.stamps[handle.index as usize] != handle.generation
    {
        return false;
    }
    arena.stamps[handle.index as usize] = 0;
    arena.links[handle.index as usize] = arena.free_head;
    arena.free_head = handle.index;
    arena.live -= 1;
    true
}

fn token_for(index: i64) -> i64 {
    if index < 0 {
        return 0;
    }
    1_i64.wrapping_shl(32) | index
}

fn node_for(index: i64, count: i64, seed: i64) -> Node {
    let left_index = index * 2 + 1;
    let right_index = index * 2 + 2;
    let left = if left_index < count {
        token_for(left_index)
    } else {
        0
    };
    let right = if right_index < count {
        token_for(right_index)
    } else {
        0
    };
    let value = index
        .wrapping_mul(1_103_515_245)
        .wrapping_add(12_345)
        .wrapping_add(seed * 97)
        & 65_535;
    Node { left, right, value }
}

fn traverse(arena: &Arena, root: i64, stack: &mut [i64]) -> i64 {
    let mut sp: usize = 0;
    stack[sp] = root;
    sp += 1;
    let mut acc: i64 = 0;
    let mut visited: i64 = 0;
    while sp > 0 {
        sp -= 1;
        let token = stack[sp];
        if token != 0 {
            let handle = handle_new(token);
            let node = arena_get_or(arena, handle, empty_node());
            acc = acc
                .wrapping_mul(1_103_515_245)
                .wrapping_add(node.value)
                .wrapping_add(12_345)
                & 0xffff_ffff;
            visited += 1;
            if node.left != 0 {
                stack[sp] = node.left;
                sp += 1;
            }
            if node.right != 0 {
                stack[sp] = node.right;
                sp += 1;
            }
        }
    }
    (acc + visited) & 0xffff_ffff
}

fn main() {
    let count: i64 = 500_000;
    let rounds: i64 = 4;
    let mut stack = vec![0_i64; count as usize];
    let mut checksum: i64 = 0;
    let mut round: i64 = 0;
    while round < rounds {
        let mut arena = arena_new(count);
        let mut index: i64 = 0;
        let mut root: i64 = 0;
        while index < count {
            let token = arena_alloc(&mut arena, node_for(index, count, round));
            if index == 0 {
                root = token;
            }
            index += 1;
        }
        let sum = traverse(&arena, root, &mut stack);
        let mut removed: i64 = 0;
        let mut k: i64 = 0;
        while k < count {
            if k - (k / 7) * 7 == 0 {
                let handle = handle_new(token_for(k));
                if arena_remove(&mut arena, handle) {
                    removed += 1;
                }
            }
            k += 1;
        }
        let live_after_remove = arena.live;
        let mut extra: i64 = 0;
        let mut added: i64 = 0;
        while added < 10_000 {
            let token = arena_alloc(&mut arena, node_for(added + 1, count, round + 7));
            extra = (extra + (token & 1_048_575)) & 0xffff_ffff;
            added += 1;
        }
        let live_after_add = arena.live;
        checksum = (checksum.wrapping_mul(31)
            + sum
            + removed * 3
            + live_after_remove
            + extra
            + live_after_add)
            & 0xffff_ffff;
        round += 1;
    }
    println!("{}", checksum);
}
