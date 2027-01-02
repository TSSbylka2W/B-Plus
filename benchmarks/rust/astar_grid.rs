const MAX_ARRAY_WORDS: i64 = 262_144;
const NODE_COUNT: i64 = 16_384;
const HEAP_LIMIT_ITEMS: i64 = 66_000;
const WEIGHTS_WORD: i64 = 0;
const G_WORD: i64 = 16_384;
const CLOSED_WORD: i64 = 32_768;
const HEAP_F_WORD: i64 = 49_152;
const HEAP_CELL_WORD: i64 = 115_152;
const STATS_WORD: i64 = 181_152;
const STATS_COUNT: i64 = 2;
const ARENA_WORDS: i64 = NODE_COUNT * 4 + HEAP_LIMIT_ITEMS * 2 + STATS_COUNT;
const INFINITY_COST: i64 = 1_125_899_906_842_624;

fn read_value(arena: &[i64], array_word: i64, index: i64, limit: i64) -> i64 {
    if array_word < 0
        || array_word >= MAX_ARRAY_WORDS
        || index < 0
        || index >= limit
    {
        return 0;
    }
    arena[(array_word + index) as usize]
}

fn write_value(arena: &mut [i64], array_word: i64, index: i64, limit: i64, value: i64) {
    if array_word < 0
        || array_word >= MAX_ARRAY_WORDS
        || index < 0
        || index >= limit
    {
        return;
    }
    arena[(array_word + index) as usize] = value;
}

fn absolute_value(value: i64) -> i64 {
    if value < 0 { -value } else { value }
}

fn heuristic(cell: i64, goal: i64) -> i64 {
    let dx = absolute_value(cell % 128 - goal % 128);
    let dy = absolute_value(cell / 128 - goal / 128);
    dx + dy
}

fn sift_down(arena: &mut [i64], heap_size: i64) {
    if heap_size <= 0 {
        return;
    }
    let last_priority = read_value(arena, HEAP_F_WORD, heap_size, HEAP_LIMIT_ITEMS);
    let last_cell = read_value(arena, HEAP_CELL_WORD, heap_size, HEAP_LIMIT_ITEMS);
    let mut position = 0_i64;
    let mut finished = 0_i64;
    while finished == 0 {
        let child = position * 2 + 1;
        if child >= heap_size {
            finished = 1;
        } else {
            let mut best = child;
            let right_child = child + 1;
            if right_child < heap_size
                && read_value(arena, HEAP_F_WORD, right_child, HEAP_LIMIT_ITEMS)
                    < read_value(arena, HEAP_F_WORD, child, HEAP_LIMIT_ITEMS)
            {
                best = right_child;
            }
            if read_value(arena, HEAP_F_WORD, best, HEAP_LIMIT_ITEMS) < last_priority {
                let best_priority = read_value(arena, HEAP_F_WORD, best, HEAP_LIMIT_ITEMS);
                let best_cell = read_value(arena, HEAP_CELL_WORD, best, HEAP_LIMIT_ITEMS);
                write_value(arena, HEAP_F_WORD, position, HEAP_LIMIT_ITEMS, best_priority);
                write_value(arena, HEAP_CELL_WORD, position, HEAP_LIMIT_ITEMS, best_cell);
                position = best;
            } else {
                finished = 1;
            }
        }
    }
    write_value(arena, HEAP_F_WORD, position, HEAP_LIMIT_ITEMS, last_priority);
    write_value(arena, HEAP_CELL_WORD, position, HEAP_LIMIT_ITEMS, last_cell);
}

fn sift_up_insert(arena: &mut [i64], insert_position: i64, cell_index: i64, priority: i64) {
    let mut position = insert_position;
    while position > 0 {
        let parent = (position - 1) / 2;
        let parent_priority = read_value(arena, HEAP_F_WORD, parent, HEAP_LIMIT_ITEMS);
        if parent_priority <= priority {
            break;
        }
        let parent_cell = read_value(arena, HEAP_CELL_WORD, parent, HEAP_LIMIT_ITEMS);
        write_value(arena, HEAP_F_WORD, position, HEAP_LIMIT_ITEMS, parent_priority);
        write_value(arena, HEAP_CELL_WORD, position, HEAP_LIMIT_ITEMS, parent_cell);
        position = parent;
    }
    write_value(arena, HEAP_F_WORD, position, HEAP_LIMIT_ITEMS, priority);
    write_value(arena, HEAP_CELL_WORD, position, HEAP_LIMIT_ITEMS, cell_index);
}

fn relax_neighbor(
    arena: &mut [i64],
    neighbor: i64,
    current_cell: i64,
    goal: i64,
    current_size: i64,
) -> i64 {
    let weight = read_value(arena, WEIGHTS_WORD, neighbor, NODE_COUNT);
    if weight <= 0 {
        return current_size;
    }
    let closed_flag = read_value(arena, CLOSED_WORD, neighbor, NODE_COUNT);
    if closed_flag != 0 {
        return current_size;
    }
    let candidate_cost = read_value(arena, G_WORD, current_cell, NODE_COUNT) + weight;
    let known_cost = read_value(arena, G_WORD, neighbor, NODE_COUNT);
    if candidate_cost >= known_cost {
        return current_size;
    }
    write_value(arena, G_WORD, neighbor, NODE_COUNT, candidate_cost);
    let mut next_size = current_size;
    if current_size < HEAP_LIMIT_ITEMS {
        let priority = candidate_cost + heuristic(neighbor, goal);
        sift_up_insert(arena, current_size, neighbor, priority);
        next_size = current_size + 1;
    }
    next_size
}

fn expand_neighbors(arena: &mut [i64], cell: i64, goal: i64, current_size: i64) -> i64 {
    let cell_x = cell % 128;
    let cell_y = cell / 128;
    let mut size = current_size;
    let mut direction = 0_i64;
    while direction < 4 {
        let mut next_x = cell_x;
        let mut next_y = cell_y;
        if direction == 0 {
            next_x -= 1;
        }
        if direction == 1 {
            next_x += 1;
        }
        if direction == 2 {
            next_y -= 1;
        }
        if direction == 3 {
            next_y += 1;
        }
        if next_x >= 0 && next_x < 128 && next_y >= 0 && next_y < 128 {
            let neighbor = next_y * 128 + next_x;
            size = relax_neighbor(arena, neighbor, cell, goal, size);
        }
        direction += 1;
    }
    size
}

fn astar(arena: &mut [i64], start_cell: i64, goal_cell: i64) -> i64 {
    let mut index = 0_i64;
    while index < NODE_COUNT {
        write_value(arena, G_WORD, index, NODE_COUNT, INFINITY_COST);
        write_value(arena, CLOSED_WORD, index, NODE_COUNT, 0);
        index += 1;
    }
    write_value(arena, G_WORD, start_cell, NODE_COUNT, 0);
    let start_priority = heuristic(start_cell, goal_cell);
    write_value(arena, HEAP_F_WORD, 0, HEAP_LIMIT_ITEMS, start_priority);
    write_value(arena, HEAP_CELL_WORD, 0, HEAP_LIMIT_ITEMS, start_cell);
    let mut heap_size = 1_i64;
    let mut visited = 0_i64;
    let mut result = -1_i64;
    while heap_size > 0 {
        let top_priority = read_value(arena, HEAP_F_WORD, 0, HEAP_LIMIT_ITEMS);
        let cell = read_value(arena, HEAP_CELL_WORD, 0, HEAP_LIMIT_ITEMS);
        heap_size -= 1;
        if heap_size > 0 {
            sift_down(arena, heap_size);
        }
        if read_value(arena, CLOSED_WORD, cell, NODE_COUNT) != 0 {
            continue;
        }
        let cell_cost = read_value(arena, G_WORD, cell, NODE_COUNT);
        let expected_priority = cell_cost + heuristic(cell, goal_cell);
        if top_priority != expected_priority {
            continue;
        }
        write_value(arena, CLOSED_WORD, cell, NODE_COUNT, 1);
        visited += 1;
        if cell == goal_cell {
            result = cell_cost;
            break;
        }
        heap_size = expand_neighbors(arena, cell, goal_cell, heap_size);
    }
    write_value(arena, STATS_WORD, 0, STATS_COUNT, visited);
    result
}

fn main() {
    let mut arena: Vec<i64> = vec![0; ARENA_WORDS as usize];
    let mut rng = 1_234_567_i64;
    let mut index = 0_i64;
    while index < NODE_COUNT {
        rng = (rng * 1_103_515_245 + 12_345) & 2_147_483_647;
        let pick = (rng >> 8) % 11;
        if pick == 0 {
            write_value(&mut arena, WEIGHTS_WORD, index, NODE_COUNT, 0);
        } else {
            let weight = ((rng >> 16) & 7) + 1;
            write_value(&mut arena, WEIGHTS_WORD, index, NODE_COUNT, weight);
        }
        index += 1;
    }
    let mut checksum = 0_i64;
    let mut query = 0_i64;
    while query < 200 {
        let start_cell = (query * 337 + 17) & 16_383;
        let goal_cell = (query * 911 + 8000) & 16_383;
        if read_value(&arena, WEIGHTS_WORD, start_cell, NODE_COUNT) == 0 {
            write_value(&mut arena, WEIGHTS_WORD, start_cell, NODE_COUNT, 1);
        }
        if read_value(&arena, WEIGHTS_WORD, goal_cell, NODE_COUNT) == 0 {
            write_value(&mut arena, WEIGHTS_WORD, goal_cell, NODE_COUNT, 2);
        }
        let cost = astar(&mut arena, start_cell, goal_cell);
        let visited = read_value(&arena, STATS_WORD, 0, STATS_COUNT);
        checksum = (checksum * 131 + (cost + 1) * 17 + visited + query) & 4_294_967_295;
        query += 1;
    }
    println!("{}", checksum);
}
