const ROUNDS: i64 = 20000;
const BUF_LEN: usize = 1024;
const SORT_LEN: usize = 64;
const SORT_LAST: usize = 63;
const HALF_INDEX: usize = 32;
const VEC_LEN: usize = 256;
const LCG_A: i64 = 1103515245;
const LCG_C: i64 = 12345;
const LCG_MASK: i64 = 2147483647;
const BYTE_MASK: i64 = 255;
const BUDGET_MASK: i64 = 65535;
const VALUE_MASK: i64 = 1023;
const DOT_MASK: i64 = 511;
const DIGIT_LOW: i64 = 48;
const DIGIT_HIGH: i64 = 57;
const QUOTE_CHAR: i64 = 34;
const COMMA_CHAR: i64 = 44;
const SPACE_CHAR: i64 = 32;
const NEWLINE_CHAR: i64 = 10;
const BACKSLASH_CHAR: i64 = 92;
const MIX_STEP: i64 = 31;
const DEC_BASE: i64 = 10;
const ESC_WEIGHT: i64 = 3;
const TOKEN_WEIGHT: i64 = 7;
const DIGIT_WEIGHT: i64 = 13;
const HASH_MULT: i64 = 131;
const SHIFT_FILL: i64 = 16;
const SHIFT_SORT: i64 = 8;
const SHIFT_LEFT: i64 = 9;
const SHIFT_RIGHT: i64 = 7;
const MODE_IDLE: i64 = 0;
const MODE_NUM: i64 = 1;
const MODE_STR: i64 = 2;
const MODE_ESC: i64 = 3;
const KIND_NUM: i64 = 1;
const KIND_QUOTE: i64 = 2;
const KIND_ESC: i64 = 3;
const KIND_SEP: i64 = 4;
const PARITY_BIT: i64 = 1;

#[derive(Clone, Copy)]
struct ParseCursor {
    mode: i64,
    acc: i64,
    tokens: i64,
    digits: i64,
}

fn lcg_next(rng: i64) -> i64 {
    (rng.wrapping_mul(LCG_A).wrapping_add(LCG_C)) & LCG_MASK
}

fn classify_byte(byte: i64) -> i64 {
    if (DIGIT_LOW..=DIGIT_HIGH).contains(&byte) {
        return KIND_NUM;
    }
    if byte == QUOTE_CHAR {
        return KIND_QUOTE;
    }
    if byte == BACKSLASH_CHAR {
        return KIND_ESC;
    }
    if byte == COMMA_CHAR || byte == SPACE_CHAR || byte == NEWLINE_CHAR {
        return KIND_SEP;
    }
    0
}

fn idle_step(cur: ParseCursor, byte: i64, kind: i64) -> ParseCursor {
    if kind == KIND_NUM {
        return ParseCursor {
            mode: MODE_NUM,
            acc: (cur.acc + byte - DIGIT_LOW) & BUDGET_MASK,
            tokens: cur.tokens,
            digits: cur.digits + 1,
        };
    }
    if kind == KIND_QUOTE {
        return ParseCursor {
            mode: MODE_STR,
            acc: cur.acc,
            tokens: cur.tokens + 1,
            digits: cur.digits,
        };
    }
    if kind == KIND_SEP {
        return ParseCursor {
            mode: MODE_IDLE,
            acc: cur.acc,
            tokens: cur.tokens + 1,
            digits: cur.digits,
        };
    }
    ParseCursor {
        mode: MODE_IDLE,
        acc: (cur.acc * MIX_STEP + byte) & BUDGET_MASK,
        tokens: cur.tokens,
        digits: cur.digits,
    }
}

fn push_digit(acc: i64, byte: i64) -> i64 {
    let digit = byte - DIGIT_LOW;
    let scaled = acc * DEC_BASE;
    if scaled < acc && acc > 0 {
        return 0;
    }
    let added = scaled + digit;
    if added < scaled {
        return 0;
    }
    added & BUDGET_MASK
}

fn number_step(cur: ParseCursor, byte: i64, kind: i64) -> ParseCursor {
    if kind == KIND_NUM {
        return ParseCursor {
            mode: MODE_NUM,
            acc: push_digit(cur.acc, byte),
            tokens: cur.tokens,
            digits: cur.digits + 1,
        };
    }
    ParseCursor {
        mode: MODE_IDLE,
        acc: (cur.acc ^ byte) & BUDGET_MASK,
        tokens: cur.tokens + 1,
        digits: cur.digits,
    }
}

fn string_step(cur: ParseCursor, byte: i64, kind: i64) -> ParseCursor {
    if kind == KIND_ESC {
        return ParseCursor {
            mode: MODE_ESC,
            acc: cur.acc,
            tokens: cur.tokens,
            digits: cur.digits,
        };
    }
    if kind == KIND_QUOTE {
        return ParseCursor {
            mode: MODE_IDLE,
            acc: cur.acc,
            tokens: cur.tokens + 1,
            digits: cur.digits,
        };
    }
    ParseCursor {
        mode: MODE_STR,
        acc: (cur.acc + byte * ESC_WEIGHT) & BUDGET_MASK,
        tokens: cur.tokens,
        digits: cur.digits,
    }
}

fn escape_step(cur: ParseCursor, byte: i64) -> ParseCursor {
    ParseCursor {
        mode: MODE_STR,
        acc: (cur.acc ^ byte) & BUDGET_MASK,
        tokens: cur.tokens,
        digits: cur.digits,
    }
}

fn parse_byte(cur: ParseCursor, byte: i64) -> ParseCursor {
    let kind = classify_byte(byte);
    if cur.mode == MODE_IDLE {
        return idle_step(cur, byte, kind);
    }
    if cur.mode == MODE_NUM {
        return number_step(cur, byte, kind);
    }
    if cur.mode == MODE_STR {
        return string_step(cur, byte, kind);
    }
    escape_step(cur, byte)
}

fn fill_stream(buf: &mut [i64; BUF_LEN], rng: i64) -> i64 {
    let mut next_rng = rng;
    let mut index = 0;
    while index < BUF_LEN {
        next_rng = lcg_next(next_rng ^ buf[index]);
        let byte_value = (next_rng >> SHIFT_FILL) & BYTE_MASK;
        buf[index] = byte_value;
        index += 1;
    }
    next_rng
}

fn parse_stream(buf: &[i64; BUF_LEN]) -> ParseCursor {
    let mut cur = ParseCursor {
        mode: MODE_IDLE,
        acc: 0,
        tokens: 0,
        digits: 0,
    };
    let mut index = 0;
    while index < BUF_LEN {
        cur = parse_byte(cur, buf[index]);
        index += 1;
    }
    cur
}

fn fill_sort(values: &mut [i64; SORT_LEN], rng: i64, mix_value: i64) -> i64 {
    let mut next_rng = rng;
    let mut index = 0;
    while index < SORT_LEN {
        next_rng = lcg_next(next_rng ^ values[index]);
        let raw_value = (next_rng >> SHIFT_SORT) & VALUE_MASK;
        values[index] = raw_value ^ (mix_value & BUDGET_MASK);
        index += 1;
    }
    next_rng
}

fn sort_values(values: &mut [i64; SORT_LEN]) {
    let mut outer_pass = 0;
    while outer_pass < SORT_LAST {
        let mut inner_pass = 0;
        while inner_pass < SORT_LAST {
            let low_value = values[inner_pass];
            let high_value = values[inner_pass + 1];
            if low_value > high_value {
                values[inner_pass] = high_value;
                values[inner_pass + 1] = low_value;
            }
            inner_pass += 1;
        }
        outer_pass += 1;
    }
}

fn fill_vectors(left: &mut [i64; VEC_LEN], right: &mut [i64; VEC_LEN], rng: i64) -> i64 {
    let mut next_rng = rng;
    let mut index = 0;
    while index < VEC_LEN {
        next_rng = lcg_next(next_rng ^ left[index]);
        left[index] = (next_rng >> SHIFT_LEFT) & DOT_MASK;
        next_rng = lcg_next(next_rng ^ right[index]);
        right[index] = (next_rng >> SHIFT_RIGHT) & BYTE_MASK;
        index += 1;
    }
    next_rng
}

fn dot_vectors(left: &[i64; VEC_LEN], right: &[i64; VEC_LEN]) -> i64 {
    let mut dot: i64 = 0;
    let mut index = 0;
    while index < VEC_LEN {
        let left_value = left[index];
        let right_value = right[index];
        if (left_value & PARITY_BIT) == 0 {
            dot += left_value * right_value;
        } else {
            dot += (left_value ^ right_value) * ESC_WEIGHT;
        }
        index += 1;
    }
    dot & LCG_MASK
}

fn main() {
    let mut buf = [0_i64; BUF_LEN];
    let mut sort_arr = [0_i64; SORT_LEN];
    let mut left_vec = [0_i64; VEC_LEN];
    let mut right_vec = [0_i64; VEC_LEN];
    let mut rng: i64 = 20270101;
    let mut checksum: i64 = 0;
    let mut total_tokens: i64 = 0;
    let mut total_digits: i64 = 0;
    let mut round: i64 = 0;
    while round < ROUNDS {
        rng = lcg_next(rng);
        rng = fill_stream(&mut buf, rng);
        let parsed = parse_stream(&buf);
        rng = fill_sort(&mut sort_arr, rng, parsed.acc);
        sort_values(&mut sort_arr);
        rng = fill_vectors(&mut left_vec, &mut right_vec, rng);
        let dot = dot_vectors(&left_vec, &right_vec);
        let sorted_sum = sort_arr[0] + sort_arr[SORT_LAST] + sort_arr[HALF_INDEX];
        let mix = (parsed.acc
            + parsed.tokens * TOKEN_WEIGHT
            + parsed.digits * DIGIT_WEIGHT
            + sorted_sum
            + dot)
            & LCG_MASK;
        checksum = (checksum * HASH_MULT + (mix & BUDGET_MASK)) & LCG_MASK;
        total_tokens = (total_tokens + parsed.tokens) & LCG_MASK;
        total_digits = (total_digits + parsed.digits) & LCG_MASK;
        round += 1;
    }
    println!("{}", checksum);
    println!("{}", total_tokens);
    println!("{}", total_digits);
}
