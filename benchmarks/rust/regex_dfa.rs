const TOTAL_BYTES: i64 = 10_518_272;
const STATE_TABLE_OFFSET: i64 = 64;
const PATTERN_OFFSET: i64 = 16_064;
const SUBSET_OFFSET: i64 = 16_128;
const TRANS_OFFSET: i64 = 24_320;
const FLAGS_OFFSET: i64 = 2_121_472;
const BUFFER_OFFSET: i64 = 2_129_664;
const BUFFER_BYTES: i64 = 8_388_608;
const STATE_LIMIT: i64 = 500;
const NONE: i64 = -1;

fn read_slot(arena: &[u8], offset: i64) -> i64 {
    if offset < 0 || offset + 8 > TOTAL_BYTES {
        return 0;
    }
    let o = offset as usize;
    i64::from_le_bytes([
        arena[o],
        arena[o + 1],
        arena[o + 2],
        arena[o + 3],
        arena[o + 4],
        arena[o + 5],
        arena[o + 6],
        arena[o + 7],
    ])
}

fn write_slot(arena: &mut [u8], offset: i64, value: i64) {
    if offset < 0 || offset + 8 > TOTAL_BYTES {
        return;
    }
    let o = offset as usize;
    let bytes = value.to_le_bytes();
    let mut k = 0;
    while k < 8 {
        arena[o + k] = bytes[k];
        k += 1;
    }
}

fn put_byte(arena: &mut [u8], offset: i64, value: i64) {
    if offset >= 0 && offset < TOTAL_BYTES {
        arena[offset as usize] = (value & 255) as u8;
    }
}

fn get_byte(arena: &[u8], offset: i64) -> i64 {
    if offset < 0 || offset >= TOTAL_BYTES {
        return 0;
    }
    arena[offset as usize] as i64
}

fn meta_get(arena: &[u8], index: i64) -> i64 {
    if index < 0 || index >= 2 {
        return 0;
    }
    read_slot(arena, (index & 1) * 8)
}

fn meta_set(arena: &mut [u8], index: i64, value: i64) {
    if index >= 0 && index < 2 {
        write_slot(arena, (index & 1) * 8, value);
    }
}

fn state_get(arena: &[u8], state_id: i64, field: i64) -> i64 {
    if state_id < 0 || state_id >= STATE_LIMIT || field < 0 || field >= 4 {
        return 0;
    }
    let slot = (state_id & 1023) * 4 + (field & 7);
    read_slot(arena, STATE_TABLE_OFFSET + (slot & 4095) * 8)
}

fn state_set(arena: &mut [u8], state_id: i64, field: i64, value: i64) -> i64 {
    if state_id < 0 || state_id >= STATE_LIMIT || field < 0 || field >= 4 {
        return NONE;
    }
    let slot = (state_id & 1023) * 4 + (field & 7);
    write_slot(arena, STATE_TABLE_OFFSET + (slot & 4095) * 8, value);
    0
}

fn pattern_get(arena: &[u8], pos: i64) -> i64 {
    if pos < 0 || pos >= 24 {
        return 0;
    }
    get_byte(arena, PATTERN_OFFSET + (pos & 31))
}

fn pattern_put(arena: &mut [u8], pos: i64, value: i64) {
    if pos >= 0 && pos < 24 {
        put_byte(arena, PATTERN_OFFSET + (pos & 31), value);
    }
}

fn subset_get(arena: &[u8], index: i64) -> i64 {
    if index < 0 || index >= 1024 {
        return 0;
    }
    read_slot(arena, SUBSET_OFFSET + (index & 1023) * 8)
}

fn subset_set(arena: &mut [u8], index: i64, value: i64) {
    if index >= 0 && index < 1024 {
        write_slot(arena, SUBSET_OFFSET + (index & 1023) * 8, value);
    }
}

fn trans_get(arena: &[u8], state: i64, byte: i64) -> i64 {
    if state < 0 || state >= 1024 || byte < 0 || byte >= 256 {
        return 0;
    }
    let slot = (state & 1023) * 256 + (byte & 255);
    read_slot(arena, TRANS_OFFSET + (slot & 262_143) * 8)
}

fn trans_set(arena: &mut [u8], state: i64, byte: i64, value: i64) {
    if state < 0 || state >= 1024 || byte < 0 || byte >= 256 {
        return;
    }
    let slot = (state & 1023) * 256 + (byte & 255);
    write_slot(arena, TRANS_OFFSET + (slot & 262_143) * 8, value);
}

fn flag_get(arena: &[u8], state: i64) -> i64 {
    if state < 0 || state >= 1024 {
        return 0;
    }
    read_slot(arena, FLAGS_OFFSET + (state & 1023) * 8)
}

fn flag_set(arena: &mut [u8], state: i64, value: i64) {
    if state >= 0 && state < 1024 {
        write_slot(arena, FLAGS_OFFSET + (state & 1023) * 8, value);
    }
}

fn buffer_get(arena: &[u8], index: i64) -> i64 {
    if index < 0 || index >= BUFFER_BYTES {
        return 0;
    }
    get_byte(arena, BUFFER_OFFSET + (index & 8_388_607))
}

fn buffer_put(arena: &mut [u8], index: i64, value: i64) {
    if index >= 0 && index < BUFFER_BYTES {
        put_byte(arena, BUFFER_OFFSET + (index & 8_388_607), value);
    }
}

fn make_fragment(start: i64, finish: i64) -> i64 {
    if start < 0 || finish < 0 {
        return NONE;
    }
    ((start & 1023) << 16) | (finish & 1023)
}

fn fragment_start(value: i64) -> i64 {
    if value < 0 { 0 } else { (value >> 16) & 1023 }
}

fn fragment_finish(value: i64) -> i64 {
    if value < 0 { 0 } else { value & 1023 }
}

fn allocate_plain(arena: &mut [u8]) -> i64 {
    let state_id = meta_get(arena, 0);
    if state_id < 0 || state_id >= STATE_LIMIT {
        return NONE;
    }
    meta_set(arena, 0, state_id + 1);
    state_set(arena, state_id, 0, NONE);
    state_set(arena, state_id, 1, NONE);
    state_set(arena, state_id, 2, NONE);
    state_set(arena, state_id, 3, 0);
    state_id
}

fn make_char_fragment(arena: &mut [u8], code: i64, wild: i64) -> i64 {
    let source = allocate_plain(arena);
    let target = allocate_plain(arena);
    if source < 0 || target < 0 {
        return NONE;
    }
    state_set(arena, source, 0, target);
    state_set(arena, source, 2, code);
    state_set(arena, source, 3, wild);
    make_fragment(source, target)
}

fn concat_fragments(arena: &mut [u8], left: i64, right: i64) -> i64 {
    if left < 0 || right < 0 {
        return NONE;
    }
    let left_finish = fragment_finish(left);
    let right_start = fragment_start(right);
    state_set(arena, left_finish, 0, right_start);
    make_fragment(fragment_start(left), fragment_finish(right))
}

fn alternate_fragments(arena: &mut [u8], left: i64, right: i64) -> i64 {
    let start = allocate_plain(arena);
    let finish = allocate_plain(arena);
    if start < 0 || finish < 0 {
        return NONE;
    }
    state_set(arena, start, 0, fragment_start(left));
    state_set(arena, start, 1, fragment_start(right));
    state_set(arena, fragment_finish(left), 0, finish);
    state_set(arena, fragment_finish(right), 0, finish);
    make_fragment(start, finish)
}

fn star_fragment(arena: &mut [u8], inner: i64) -> i64 {
    let start = allocate_plain(arena);
    let finish = allocate_plain(arena);
    if start < 0 || finish < 0 {
        return NONE;
    }
    let inner_start = fragment_start(inner);
    state_set(arena, start, 0, inner_start);
    state_set(arena, start, 1, finish);
    state_set(arena, fragment_finish(inner), 0, inner_start);
    state_set(arena, fragment_finish(inner), 1, finish);
    make_fragment(start, finish)
}

fn parse_atom(arena: &mut [u8]) -> i64 {
    let parse_pos = meta_get(arena, 1);
    let code = pattern_get(arena, parse_pos);
    if code == 40 {
        meta_set(arena, 1, parse_pos + 1);
        let inner = parse_alternation(arena);
        let close_pos = meta_get(arena, 1);
        if close_pos < 24 && pattern_get(arena, close_pos) == 41 {
            meta_set(arena, 1, close_pos + 1);
        }
        return inner;
    }
    meta_set(arena, 1, parse_pos + 1);
    if code == 46 {
        return make_char_fragment(arena, 0, 1);
    }
    make_char_fragment(arena, code & 255, 0)
}

fn parse_sequence(arena: &mut [u8]) -> i64 {
    let mut result = {
        let state = allocate_plain(arena);
        make_fragment(state, state)
    };
    while meta_get(arena, 1) < 24 {
        let parse_pos = meta_get(arena, 1);
        let code = pattern_get(arena, parse_pos);
        if code == 41 || code == 124 {
            break;
        }
        let mut atom = parse_atom(arena);
        while meta_get(arena, 1) < 24
            && pattern_get(arena, meta_get(arena, 1)) == 42
        {
            let star_pos = meta_get(arena, 1);
            meta_set(arena, 1, star_pos + 1);
            atom = star_fragment(arena, atom);
        }
        result = concat_fragments(arena, result, atom);
    }
    result
}

fn parse_alternation(arena: &mut [u8]) -> i64 {
    let mut result = parse_sequence(arena);
    while meta_get(arena, 1) < 24 {
        let parse_pos = meta_get(arena, 1);
        if pattern_get(arena, parse_pos) != 124 {
            break;
        }
        meta_set(arena, 1, parse_pos + 1);
        let right = parse_sequence(arena);
        result = alternate_fragments(arena, result, right);
    }
    result
}

fn closure_expand(arena: &[u8], state_id: i64, mask: i64) -> i64 {
    if state_id < 0 || state_id >= 63 || ((mask >> state_id) & 1) == 0 {
        return mask;
    }
    if state_get(arena, state_id, 2) >= 0 {
        return mask;
    }
    let mut expanded = mask;
    let first = state_get(arena, state_id, 0);
    if first >= 0 && first < 63 && ((expanded >> first) & 1) == 0 {
        expanded |= 1 << first;
    }
    let second = state_get(arena, state_id, 1);
    if second >= 0 && second < 63 && ((expanded >> second) & 1) == 0 {
        expanded |= 1 << second;
    }
    expanded
}

fn epsilon_closure(arena: &[u8], states_count: i64, start_mask: i64) -> i64 {
    if states_count < 0 || states_count > STATE_LIMIT {
        return start_mask;
    }
    let mut current = start_mask;
    let mut previous = NONE;
    while current != previous {
        previous = current;
        let mut state_id = 0_i64;
        while state_id < states_count && state_id < STATE_LIMIT {
            current = closure_expand(arena, state_id, current);
            state_id += 1;
        }
    }
    current
}

fn move_set(arena: &[u8], states_count: i64, mask: i64, byte: i64) -> i64 {
    if states_count < 0 || states_count > STATE_LIMIT || mask < 0 || byte < 0 || byte >= 256 {
        return 0;
    }
    let mut moved = 0_i64;
    let mut state_id = 0_i64;
    while state_id < states_count && state_id < STATE_LIMIT {
        if state_id < 63 && ((mask >> state_id) & 1) != 0 {
            let code = state_get(arena, state_id, 2);
            if code >= 0 {
                let wild = state_get(arena, state_id, 3);
                if code == byte || wild != 0 {
                    let target = state_get(arena, state_id, 0);
                    if target >= 0 && target < 63 {
                        moved |= 1 << target;
                    }
                }
            }
        }
        state_id += 1;
    }
    moved
}

fn dfa_intern_subset(arena: &mut [u8], subset_count: i64, closed: i64) -> i64 {
    if subset_count <= 0 || subset_count > 1024 || closed == 0 {
        return 0;
    }
    let mut found = 1_i64;
    while found < subset_count && found < 1024 {
        if subset_get(arena, found) == closed {
            return found;
        }
        found += 1;
    }
    if subset_count >= 1024 {
        return 0;
    }
    subset_set(arena, subset_count, closed);
    subset_count
}

fn build_dfa(arena: &mut [u8], start_state: i64, accept_state: i64) -> i64 {
    if start_state < 0 || start_state >= 63 || accept_state < 0 || accept_state >= 63 {
        return 0;
    }
    let nfa_states = meta_get(arena, 0);
    let initial = epsilon_closure(arena, nfa_states, 1 << start_state);
    let mut count = 1_i64;
    if initial != 0 {
        subset_set(arena, 1, initial);
        count = 2;
    }
    let mut queue = 1_i64;
    while queue < count && queue < 1024 {
        let subset_mask = subset_get(arena, queue);
        let mut byte = 0_i64;
        while byte < 256 {
            let moved = move_set(arena, nfa_states, subset_mask, byte);
            let closed = epsilon_closure(arena, nfa_states, moved);
            let target = dfa_intern_subset(arena, count, closed);
            if target == count {
                count += 1;
            }
            trans_set(arena, queue, byte, target);
            byte += 1;
        }
        queue += 1;
    }
    let mut index = 0_i64;
    while index < count && index < 1024 {
        let subset_mask = subset_get(arena, index);
        let flag = if index > 0 && ((subset_mask >> accept_state) & 1) != 0 { 1 } else { 0 };
        flag_set(arena, index, flag);
        index += 1;
    }
    count
}

fn write_pattern(arena: &mut [u8]) {
    let bytes = b"(a|b)*a(a|b)(a|b)b(a|b)*";
    let mut i = 0_i64;
    while i < 24 {
        pattern_put(arena, i, bytes[i as usize] as i64);
        i += 1;
    }
}

fn fill_input(arena: &mut [u8]) {
    let mut rng = 424_242_i64;
    let mut index = 0_i64;
    while index < BUFFER_BYTES {
        rng = (rng * 1_103_515_245 + 12_345) & 2_147_483_647;
        let pick = (rng >> 16) & 7;
        let mut code = 97_i64;
        if pick >= 6 {
            code = 99 + (pick & 1);
        } else if pick >= 3 {
            code = 98;
        }
        buffer_put(arena, index, code);
        index += 1;
    }
}

fn scan_input(arena: &[u8], length: i64, start_state: i64) -> i64 {
    if length < 0 || start_state < 0 || start_state >= 1024 {
        return 0;
    }
    let mut current_state = start_state;
    let mut matches = 0_i64;
    let mut rolling = 0_i64;
    let mut index = 0_i64;
    while index < length {
        if current_state < 0 || current_state >= 1024 {
            return 0;
        }
        let byte = buffer_get(arena, index);
        let next_state = trans_get(arena, current_state, byte);
        rolling = (rolling * 131 + next_state) & 4_294_967_295;
        if flag_get(arena, next_state) != 0 {
            matches += 1;
            current_state = start_state;
        } else {
            current_state = next_state;
        }
        index += 1;
    }
    (matches * 7919 + rolling) & 4_294_967_295
}

fn main() {
    let mut arena: Vec<u8> = vec![0; TOTAL_BYTES as usize];
    write_pattern(&mut arena);
    meta_set(&mut arena, 0, 0);
    meta_set(&mut arena, 1, 0);
    let parsed = parse_alternation(&mut arena);
    let wild = make_char_fragment(&mut arena, 0, 1);
    let prefix = star_fragment(&mut arena, wild);
    let full = concat_fragments(&mut arena, prefix, parsed);
    let dfa_states = build_dfa(&mut arena, fragment_start(full), fragment_finish(full));
    fill_input(&mut arena);
    let scan = scan_input(&arena, BUFFER_BYTES, 1);
    let nfa_states = meta_get(&arena, 0);
    let checksum = (scan + nfa_states * 131 + dfa_states * 17) & 4_294_967_295;
    println!("{}", checksum);
}
