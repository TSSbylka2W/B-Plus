pub const WORK_BYTES: i64 = 65_536;
const C_LBRACE: i64 = 123;
const C_RBRACE: i64 = 125;
const C_LBRACKET: i64 = 91;
const C_RBRACKET: i64 = 93;
const C_COMMA: i64 = 44;
const C_COLON: i64 = 58;
const C_QUOTE: i64 = 34;
const C_BACKSLASH: i64 = 92;
const C_SPACE: i64 = 32;
const C_TAB: i64 = 9;
const C_LF: i64 = 10;
const C_CR: i64 = 13;

pub fn put_byte(arena: &mut [u8], offset: i64, value: i64) -> i64 {
    if offset < 0 || offset >= WORK_BYTES {
        return offset;
    }
    arena[offset as usize] = (value & 255) as u8;
    offset + 1
}

pub fn get_byte(arena: &[u8], offset: i64) -> i64 {
    if offset < 0 || offset >= WORK_BYTES {
        return 0;
    }
    arena[offset as usize] as i64
}

fn bounds_ok(start: i64, len: i64) -> bool {
    start >= 0 && start <= len && len > 0 && len <= WORK_BYTES
}

pub fn append_digits(arena: &mut [u8], cursor: i64, number: i64) -> i64 {
    if cursor < 0 || cursor >= WORK_BYTES || number < 0 {
        return cursor;
    }
    let mut divisor = 1_i64;
    while divisor > 0 && divisor <= number / 10 {
        divisor *= 10;
    }
    let mut left = number;
    let mut position = cursor;
    while divisor > 0 && position < WORK_BYTES {
        let digit = (left / divisor) % 10;
        position = put_byte(arena, position, 48 + digit);
        left -= digit * divisor;
        divisor /= 10;
    }
    position
}

fn append_text(arena: &mut [u8], mut cursor: i64, text: &[u8]) -> i64 {
    let mut i = 0;
    while i < text.len() {
        cursor = put_byte(arena, cursor, text[i] as i64);
        i += 1;
    }
    cursor
}

pub fn build_json(arena: &mut [u8], id: i64, count: i64, index: i64) -> i64 {
    if id < 0 || count < 0 || index < 0 {
        return 0;
    }
    let mut cursor = 0_i64;
    cursor = append_text(arena, cursor, b"{\"id\":");
    cursor = append_digits(arena, cursor, id);
    cursor = append_text(arena, cursor, b",\"n\":");
    cursor = append_digits(arena, cursor, count);
    cursor = append_text(arena, cursor, b",\"s\":\"item");
    cursor = append_digits(arena, cursor, index);
    cursor = append_text(arena, cursor, b"\"}");
    if cursor > WORK_BYTES {
        return 0;
    }
    cursor
}

fn is_whitespace(code: i64) -> bool {
    code == C_SPACE || code == C_TAB || code == C_LF || code == C_CR
}

fn is_delimiter(code: i64) -> bool {
    is_whitespace(code) || code == C_COMMA || code == C_RBRACE || code == C_RBRACKET
}

fn is_forbidden(code: i64) -> bool {
    code == C_QUOTE || code == C_LBRACE || code == C_LBRACKET || code == C_COLON
}

fn skip_ws(arena: &[u8], start: i64, len: i64) -> i64 {
    if start < 0 || start > len || len > WORK_BYTES {
        return start;
    }
    let mut position = start;
    while position < len {
        if is_whitespace(get_byte(arena, position)) {
            position += 1;
        } else {
            return position;
        }
    }
    position
}

fn skip_string(arena: &[u8], start: i64, len: i64) -> i64 {
    if start < 0 || start >= len || len > WORK_BYTES {
        return -1;
    }
    if get_byte(arena, start) != C_QUOTE {
        return -1;
    }
    let mut position = start + 1;
    while position < len {
        let code = get_byte(arena, position);
        if code == C_QUOTE {
            return position + 1;
        }
        if code == C_BACKSLASH {
            position += 2;
        } else {
            position += 1;
        }
    }
    -1
}

fn skip_primitive(arena: &[u8], start: i64, len: i64) -> i64 {
    if start < 0 || start >= len || len > WORK_BYTES {
        return -1;
    }
    let mut position = start;
    while position < len {
        let code = get_byte(arena, position);
        if is_delimiter(code) {
            break;
        }
        if is_forbidden(code) {
            return -1;
        }
        position += 1;
    }
    if position == start {
        -1
    } else {
        position
    }
}

fn validate_member(arena: &[u8], start: i64, len: i64) -> i64 {
    let mut position = skip_string(arena, start, len);
    if position < 0 {
        return -1;
    }
    position = skip_ws(arena, position, len);
    if position >= len || get_byte(arena, position) != C_COLON {
        return -1;
    }
    position = skip_ws(arena, position + 1, len);
    if position >= len {
        return -1;
    }
    if get_byte(arena, position) == C_QUOTE {
        return skip_string(arena, position, len);
    }
    skip_primitive(arena, position, len)
}

fn validate_object(arena: &[u8], start: i64, len: i64) -> i64 {
    let mut position = skip_ws(arena, start, len);
    if position >= len || get_byte(arena, position) != C_LBRACE {
        return -1;
    }
    position = skip_ws(arena, position + 1, len);
    if position < len && get_byte(arena, position) == C_RBRACE {
        return position + 1;
    }
    while position < len {
        position = validate_member(arena, position, len);
        if position < 0 {
            return -1;
        }
        position = skip_ws(arena, position, len);
        if position >= len {
            return -1;
        }
        let separator = get_byte(arena, position);
        if separator == C_RBRACE {
            return position + 1;
        }
        if separator != C_COMMA {
            return -1;
        }
        position = skip_ws(arena, position + 1, len);
    }
    -1
}

pub fn json_valid(arena: &[u8], len: i64) -> i64 {
    if !bounds_ok(0, len) {
        return 0;
    }
    let mut position = skip_ws(arena, 0, len);
    if position >= len || get_byte(arena, position) != C_LBRACE {
        return 0;
    }
    position = validate_object(arena, position, len);
    if position < 0 {
        return 0;
    }
    position = skip_ws(arena, position, len);
    if position == len { 1 } else { 0 }
}

fn key_matches(arena: &[u8], position: i64, len: i64, kind: i64) -> i64 {
    if len < 4 || position < 0 || position > len - 4 {
        return 0;
    }
    if get_byte(arena, position) != C_QUOTE {
        return 0;
    }
    let c1 = get_byte(arena, position + 1);
    let c2 = get_byte(arena, position + 2);
    if kind == 0 {
        if c1 == 105 && c2 == 100 && get_byte(arena, position + 3) == C_QUOTE {
            return 4;
        }
        return 0;
    }
    if c2 != C_QUOTE {
        return 0;
    }
    if kind == 1 {
        return if c1 == 110 { 3 } else { 0 };
    }
    if c1 == 115 { 3 } else { 0 }
}

fn probe_key(arena: &[u8], position: i64, len: i64, kind: i64) -> i64 {
    let match_length = key_matches(arena, position, len, kind);
    if match_length <= 0 {
        return -1;
    }
    let mut next = skip_ws(arena, position + match_length, len);
    if next >= len || get_byte(arena, next) != C_COLON {
        return -1;
    }
    next = skip_ws(arena, next + 1, len);
    if next >= len {
        return -1;
    }
    next
}

fn find_value(arena: &[u8], len: i64, kind: i64) -> i64 {
    if !bounds_ok(0, len) {
        return -1;
    }
    let mut position = 0_i64;
    while position < len {
        let value = probe_key(arena, position, len, kind);
        if value >= 0 {
            return value;
        }
        position += 1;
    }
    -1
}

pub fn get_i64_value(arena: &[u8], len: i64, kind: i64) -> i64 {
    let mut position = find_value(arena, len, kind);
    if position < 0 {
        return 0;
    }
    let mut sign = 1_i64;
    if get_byte(arena, position) == 45 {
        sign = -1;
        position += 1;
    }
    let mut parsed = 0_i64;
    while position < len {
        let code = get_byte(arena, position);
        if code < 48 || code > 57 {
            break;
        }
        parsed = parsed * 10 + (code - 48);
        position += 1;
    }
    parsed * sign
}

fn decode_escape(code: i64) -> i64 {
    if code == 110 {
        10
    } else if code == 114 {
        13
    } else if code == 116 {
        9
    } else {
        code
    }
}

pub fn get_string_packed(arena: &[u8], len: i64, kind: i64) -> i64 {
    let start = find_value(arena, len, kind);
    if start < 0 || get_byte(arena, start) != C_QUOTE {
        return 0;
    }
    let mut position = start + 1;
    let mut decoded_count = 0_i64;
    let mut first_byte = 0_i64;
    while position < len {
        let code = get_byte(arena, position);
        if code == C_QUOTE {
            return (decoded_count << 8) | first_byte;
        }
        let mut stride = 1_i64;
        let mut decoded = code;
        if code == C_BACKSLASH && position + 1 < len {
            decoded = decode_escape(get_byte(arena, position + 1));
            stride = 2;
        }
        decoded_count += 1;
        if decoded_count == 1 {
            first_byte = decoded & 255;
        }
        position += stride;
    }
    0
}
mod http_json_serde_ext1;
use self::http_json_serde_ext1::main;
