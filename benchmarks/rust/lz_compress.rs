const INPUT_BYTES: i64 = 262_144;
const STORAGE_BYTES: i64 = 4_718_592;
const BUCKET_MASK: i64 = 32_767;
const MAX_LENGTH: i64 = 32;
const HEADS_OFFSET: i64 = 262_144;
const PREV_OFFSET: i64 = 524_288;
const OUT_OFFSET: i64 = 2_621_440;
const MAX_STEPS: i64 = 12;
const MAX_DISTANCE: i64 = 65_535;
const PACKED_SCALE: i64 = 64;
const PACKED_MASK: i64 = 63;
const BUCKET_COUNT: i64 = 32_768;
const ROUND_COUNT: i64 = 4;
const HEAD_SENTINEL: i64 = -1;
const RNG_SEED: i64 = 12_345;
const ROUND_MULTIPLIER: i64 = 7_919;
const RNG_MULTIPLIER: i64 = 1_103_515_245;
const RNG_ADDEND: i64 = 12_345;
const RNG_MASK: i64 = 2_147_483_647;
const WORD_MASK: i64 = 4_294_967_295;
const MATCH_MIN: i64 = 4;
const TOKEN_SCALE: i64 = 64;

fn get_byte(arena: &[u8], offset: i64) -> i64 {
    if offset < 0 || offset >= INPUT_BYTES {
        return 0;
    }
    arena[offset as usize] as i64
}

fn put_byte(arena: &mut [u8], offset: i64, value: i64) {
    if offset < 0 || offset >= INPUT_BYTES {
        return;
    }
    arena[offset as usize] = (value & 255) as u8;
}

fn read_slot(arena: &[u8], offset: i64) -> i64 {
    if offset < 0 || offset + 8 > STORAGE_BYTES {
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
    if offset < 0 || offset + 8 > STORAGE_BYTES {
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

fn bucket_at(arena: &[u8], position: i64) -> i64 {
    let b0 = get_byte(arena, position);
    let b1 = get_byte(arena, position + 1);
    let b2 = get_byte(arena, position + 2);
    ((b0 * 251 + b1) * 251 + b2) & BUCKET_MASK
}

fn common_len(arena: &[u8], first: i64, second: i64, input_length: i64, cap: i64) -> i64 {
    let mut length = 0_i64;
    while length < cap
        && input_length - second > length
        && get_byte(arena, first + length) == get_byte(arena, second + length)
    {
        length += 1;
    }
    length
}

fn candidate_length(arena: &[u8], candidate: i64, position: i64, input_length: i64) -> i64 {
    let current_first = get_byte(arena, position);
    let candidate_first = get_byte(arena, candidate);
    let current_second = get_byte(arena, position + 1);
    let candidate_second = get_byte(arena, candidate + 1);
    if current_first != candidate_first || current_second != candidate_second {
        return 0;
    }
    common_len(arena, candidate, position, input_length, MAX_LENGTH)
}

fn find_best_match(arena: &[u8], position: i64, input_length: i64) -> i64 {
    if input_length - position <= 2 {
        return 0;
    }
    let mut best_length = 0_i64;
    let mut best_offset = 0_i64;
    let bucket = bucket_at(arena, position);
    let head_offset = HEADS_OFFSET + bucket * 8;
    let mut candidate = read_slot(arena, head_offset);
    let mut steps = 0_i64;
    while candidate >= 0 && steps < MAX_STEPS {
        let distance = position - candidate;
        if distance > MAX_DISTANCE {
            candidate = -1;
        } else {
            let match_length = candidate_length(arena, candidate, position, input_length);
            if match_length > best_length {
                best_length = match_length;
                best_offset = distance;
            }
            let previous_offset = PREV_OFFSET + candidate * 8;
            candidate = read_slot(arena, previous_offset);
            steps += 1;
        }
    }
    best_offset * PACKED_SCALE + best_length
}

fn insert_position(arena: &mut [u8], position: i64, input_length: i64) {
    if input_length - position > 2 {
        let bucket = bucket_at(arena, position);
        let head_offset = HEADS_OFFSET + bucket * 8;
        let previous = read_slot(arena, head_offset);
        let previous_offset = PREV_OFFSET + position * 8;
        write_slot(arena, previous_offset, previous);
        write_slot(arena, head_offset, position);
    }
}

fn insert_span(arena: &mut [u8], start_position: i64, span_length: i64, input_length: i64) {
    let mut offset_step = 1_i64;
    while offset_step < span_length {
        let position = start_position + offset_step;
        insert_position(arena, position, input_length);
        offset_step += 1;
    }
}

fn prepare_round(arena: &mut [u8], round: i64) {
    let mut rng = RNG_SEED + round * ROUND_MULTIPLIER;
    let mut index = 0_i64;
    while index < INPUT_BYTES {
        rng = (rng * RNG_MULTIPLIER + RNG_ADDEND) & RNG_MASK;
        put_byte(arena, index, (rng >> 16) & 255);
        index += 1;
    }
    let mut head_index = 0_i64;
    while head_index < BUCKET_COUNT {
        write_slot(arena, HEADS_OFFSET + head_index * 8, HEAD_SENTINEL);
        head_index += 1;
    }
}

fn main() {
    let mut arena: Vec<u8> = vec![0; STORAGE_BYTES as usize];
    let mut checksum = 0_i64;
    let mut round = 0_i64;
    while round < ROUND_COUNT {
        prepare_round(&mut arena, round);
        let mut position = 0_i64;
        let mut tokens = 0_i64;
        let mut literals = 0_i64;
        let mut matches = 0_i64;
        while position < INPUT_BYTES {
            let packed = find_best_match(&arena, position, INPUT_BYTES);
            let best_offset = packed / PACKED_SCALE;
            let best_length = packed & PACKED_MASK;
            insert_position(&mut arena, position, INPUT_BYTES);
            if best_length >= MATCH_MIN {
                let token = 0 - (best_offset * TOKEN_SCALE + best_length);
                write_slot(&mut arena, OUT_OFFSET + tokens * 8, token);
                tokens += 1;
                matches += 1;
                insert_span(&mut arena, position, best_length, INPUT_BYTES);
                checksum = (checksum * RNG_MULTIPLIER + (token & WORD_MASK) + RNG_ADDEND) & WORD_MASK;
                position += best_length;
            } else {
                let literal_token = get_byte(&arena, position) + 1;
                write_slot(&mut arena, OUT_OFFSET + tokens * 8, literal_token);
                tokens += 1;
                literals += 1;
                checksum = (checksum * RNG_MULTIPLIER + literal_token + RNG_ADDEND) & WORD_MASK;
                position += 1;
            }
        }
        let first_token = read_slot(&arena, OUT_OFFSET);
        let encoded_size = tokens * 17 + literals * 3 + matches * 29;
        checksum = (checksum + encoded_size + (first_token & 255)) & WORD_MASK;
        round += 1;
    }
    println!("{}", checksum);
}
