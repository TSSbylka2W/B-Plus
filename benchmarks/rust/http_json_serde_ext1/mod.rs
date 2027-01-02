use super::{
    append_digits, build_json, get_byte, get_i64_value, get_string_packed, json_valid, put_byte,
    WORK_BYTES,
};

const RESPONSE_OFFSET: i64 = 32_768;
const OFFSET_MASK: i64 = 65_535;

fn append_http_prefix(arena: &mut [u8], cursor: i64) -> i64 {
    let mut position = cursor;
    let prefix = b"HTTP/1.1 ";
    let mut i = 0;
    while i < prefix.len() {
        position = put_byte(arena, position, prefix[i] as i64);
        i += 1;
    }
    position
}

fn append_headers_prefix(arena: &mut [u8], cursor: i64) -> i64 {
    let mut position = cursor;
    let text = b"\r\nContent-Type: application/json\r\nContent-Length: ";
    let mut i = 0;
    while i < text.len() {
        position = put_byte(arena, position, text[i] as i64);
        i += 1;
    }
    position
}

fn append_connection_tail(arena: &mut [u8], cursor: i64) -> i64 {
    let mut position = cursor;
    let text = b"\r\nConnection: close\r\n\r\n";
    let mut i = 0;
    while i < text.len() {
        position = put_byte(arena, position, text[i] as i64);
        i += 1;
    }
    position
}

fn append_reason(arena: &mut [u8], cursor: i64, code: i64) -> i64 {
    if code == 200 {
        let text = b"OK";
        let mut position = cursor;
        let mut i = 0;
        while i < text.len() {
            position = put_byte(arena, position, text[i] as i64);
            i += 1;
        }
        position
    } else {
        let text = b"Unknown";
        let mut position = cursor;
        let mut i = 0;
        while i < text.len() {
            position = put_byte(arena, position, text[i] as i64);
            i += 1;
        }
        position
    }
}

fn copy_range(arena: &mut [u8], dest: i64, source: i64, length: i64) -> i64 {
    if dest < 0 || source < 0 || length < 0 {
        return -1;
    }
    if length > WORK_BYTES - dest || length > WORK_BYTES - source {
        return -1;
    }
    let mut offset = 0_i64;
    while offset < length {
        let source_index = (source + offset) & OFFSET_MASK;
        let dest_index = (dest + offset) & OFFSET_MASK;
        let value = get_byte(arena, source_index);
        put_byte(arena, dest_index, value);
        offset += 1;
    }
    (dest + length) & OFFSET_MASK
}

fn build_response(arena: &mut [u8], response_offset: i64, text_length: i64) -> i64 {
    if response_offset < 0 || response_offset >= WORK_BYTES || text_length < 0 {
        return 0;
    }
    let mut cursor = append_http_prefix(arena, response_offset);
    cursor = append_digits(arena, cursor, 200);
    cursor = put_byte(arena, cursor, 32);
    cursor = append_reason(arena, cursor, 200);
    cursor = append_headers_prefix(arena, cursor);
    cursor = append_digits(arena, cursor, text_length);
    cursor = append_connection_tail(arena, cursor);
    cursor = copy_range(arena, cursor, 0, text_length);
    if cursor < 0 {
        return 0;
    }
    cursor - response_offset
}

fn prefix_matches(arena: &[u8], response_offset: i64, response_length: i64) -> bool {
    if response_length < 12 {
        return false;
    }
    let bytes = [b'H' as i64, b'T' as i64, b'T' as i64, b'P' as i64];
    let mut i = 0_i64;
    while i < 4 {
        let index = (response_offset + i) & OFFSET_MASK;
        if get_byte(arena, index) != bytes[i as usize] {
            return false;
        }
        i += 1;
    }
    true
}

fn http_status_code(arena: &[u8], response_offset: i64, response_length: i64) -> i64 {
    if !prefix_matches(arena, response_offset, response_length) {
        return 0;
    }
    let mut relative = 0_i64;
    while relative + 2 < response_length {
        let index = (response_offset + relative) & OFFSET_MASK;
        if get_byte(arena, index) == 32 {
            break;
        }
        relative += 1;
    }
    if relative + 3 >= response_length {
        return 0;
    }
    let a = get_byte(arena, (response_offset + relative + 1) & OFFSET_MASK) - 48;
    let b = get_byte(arena, (response_offset + relative + 2) & OFFSET_MASK) - 48;
    let c = get_byte(arena, (response_offset + relative + 3) & OFFSET_MASK) - 48;
    if a < 0 || a > 57 || b < 0 || b > 57 || c < 0 || c > 57 {
        return 0;
    }
    a * 100 + b * 10 + c
}

fn header_end_position(arena: &[u8], response_offset: i64, response_length: i64) -> i64 {
    if response_length <= 3 {
        return -1;
    }
    let mut relative = 0_i64;
    while relative + 3 < response_length {
        let i0 = (response_offset + relative) & OFFSET_MASK;
        let i1 = (response_offset + relative + 1) & OFFSET_MASK;
        let i2 = (response_offset + relative + 2) & OFFSET_MASK;
        let i3 = (response_offset + relative + 3) & OFFSET_MASK;
        if get_byte(arena, i0) == 13
            && get_byte(arena, i1) == 10
            && get_byte(arena, i2) == 13
            && get_byte(arena, i3) == 10
        {
            return relative;
        }
        relative += 1;
    }
    -1
}

fn hash_string_range(arena: &[u8], start: i64, count: i64) -> i64 {
    if start < 0 {
        return 0;
    }
    let mut hash = 0_i64;
    let mut offset = 0_i64;
    while offset < count {
        let index = (start + offset) & OFFSET_MASK;
        hash = (hash * 131 + get_byte(arena, index)) & 4_294_967_295;
        offset += 1;
    }
    hash
}

fn line_end_position(arena: &[u8], response_offset: i64, line_start: i64, limit_end: i64) -> i64 {
    let mut position = line_start;
    while position < limit_end {
        let index = (response_offset + position) & OFFSET_MASK;
        if get_byte(arena, index) == 10 {
            return position;
        }
        position += 1;
    }
    position
}

fn line_is_content_type(
    arena: &[u8],
    response_offset: i64,
    line_start: i64,
    line_end: i64,
) -> bool {
    if line_end - line_start < 14 {
        return false;
    }
    let name_start = (response_offset + line_start) & OFFSET_MASK;
    if hash_string_range(arena, name_start, 12) != 1_608_073_398 {
        return false;
    }
    let colon_index = (response_offset + line_start + 12) & OFFSET_MASK;
    get_byte(arena, colon_index) == 58
}

fn skip_space_run(arena: &[u8], response_offset: i64, value_start: i64, line_end: i64) -> i64 {
    let mut position = value_start;
    while position < line_end {
        let index = (response_offset + position) & OFFSET_MASK;
        if get_byte(arena, index) != 32 {
            return position;
        }
        position += 1;
    }
    position
}

fn trim_line_cr(arena: &[u8], response_offset: i64, value_start: i64, line_end: i64) -> i64 {
    let mut position = line_end;
    while position > value_start {
        let index = (response_offset + position - 1) & OFFSET_MASK;
        if get_byte(arena, index) != 13 {
            return position;
        }
        position -= 1;
    }
    position
}

fn header_matches_json(arena: &[u8], response_offset: i64, response_length: i64) -> bool {
    let header_end = header_end_position(arena, response_offset, response_length);
    if header_end < 0 {
        return false;
    }
    let mut line_start = 0_i64;
    while line_start < header_end {
        let line_end = line_end_position(arena, response_offset, line_start, header_end);
        if line_is_content_type(arena, response_offset, line_start, line_end) {
            let raw_start = line_start + 13;
            let value_start = skip_space_run(arena, response_offset, raw_start, line_end);
            let value_end = trim_line_cr(arena, response_offset, value_start, line_end);
            if value_end - value_start != 16 {
                return false;
            }
            let value_index = (response_offset + value_start) & OFFSET_MASK;
            return hash_string_range(arena, value_index, 16) == 2_735_794_323;
        }
        line_start = line_end + 1;
    }
    false
}

fn body_hash(arena: &[u8], start: i64, count: i64) -> i64 {
    if start < 0 || count <= 0 {
        return 0;
    }
    let mut hash = 0_i64;
    let mut offset = 0_i64;
    while offset < count {
        let index = (start + offset) & OFFSET_MASK;
        hash = (hash * 131 + get_byte(arena, index)) & 4_294_967_295;
        offset += 1;
    }
    hash
}

pub(super) fn main() {
    let mut arena: Vec<u8> = vec![0; WORK_BYTES as usize];
    let mut acc = 0_i64;
    let mut i = 0_i64;
    while i < 50_000 {
        let identifier = i + 1000;
        let count_value = (i * 37 + 5) & 65_535;
        let text_len = build_json(&mut arena, identifier, count_value, i);
        let flag = json_valid(&arena, text_len);
        let parsed_id = get_i64_value(&arena, text_len, 0);
        let parsed_n = get_i64_value(&arena, text_len, 1);
        let packed = get_string_packed(&arena, text_len, 2);
        let s_len = packed >> 8;
        let first = packed & 255;
        let response_len = build_response(&mut arena, RESPONSE_OFFSET, text_len);
        let status = http_status_code(&arena, RESPONSE_OFFSET, response_len);
        let header_match = header_matches_json(&arena, RESPONSE_OFFSET, response_len);
        let header_len = if header_match { 16 } else { 0 };
        let header_end = header_end_position(&arena, RESPONSE_OFFSET, response_len);
        let mut body_len = 0_i64;
        let mut body_sum = 0_i64;
        if header_end >= 0 {
            let body_start = RESPONSE_OFFSET + header_end + 4;
            body_len = response_len - header_end - 4;
            body_sum = body_hash(&arena, body_start, body_len);
        }
        let total = flag
            + parsed_id
            + parsed_n
            + s_len
            + first
            + status
            + header_len
            + body_len
            + body_sum
            + text_len
            + 12_345;
        acc = (acc * 1_103_515_245 + total) & 4_294_967_295;
        i += 1;
    }
    println!("{}", acc);
}
