use super::{build_json, get_i64, get_string, http_body, http_header_value, http_response, http_status_code, json_valid};

pub(super) fn main() {
    let mut acc: i64 = 0;
    let mut i: i64 = 0;
    while i < 50_000 {
        let id = i + 1000;
        let n = (i * 37 + 5) & 65_535;
        let text = build_json(id, n, i);
        let valid = json_valid(&text);
        let parsed_id = get_i64(&text, "id");
        let parsed_n = get_i64(&text, "n");
        let parsed_s = get_string(&text, "s");
        let s_len = parsed_s.len() as i64;
        let first = match parsed_s.as_bytes().first() {
            Some(byte) => *byte as i64,
            None => 0,
        };
        let response = http_response(200, "application/json", &text);
        let status = http_status_code(&response);
        let header = http_header_value(&response, "Content-Type");
        let header_len: i64 = if header == "application/json" { 16 } else { 0 };
        let body = http_body(&response);
        let body_len = body.len() as i64;
        let mut body_hash: i64 = 0;
        for byte in body.as_bytes() {
            body_hash = body_hash.wrapping_mul(131).wrapping_add(*byte as i64) & 0xffff_ffff;
        }
        let text_len = text.len() as i64;
        let flag: i64 = if valid { 1 } else { 0 };
        acc = acc
            .wrapping_mul(1_103_515_245)
            .wrapping_add(flag + parsed_id + parsed_n + s_len + first + status + header_len + body_len + body_hash + text_len + 12_345)
            & 0xffff_ffff;
        i += 1;
    }
    println!("{}", acc);
}
