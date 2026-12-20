use crate::vm_test_support::lower_source;
use std::path::{Path, PathBuf};

fn std_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../std")
        .join(name)
}

fn run_std(name: &str, body: &str) -> Result<String, String> {
    let path = std_path(name);
    let source = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
    let combined = format!("{source}\n{body}");
    let file = path.to_string_lossy().into_owned();
    let mir = lower_source(&combined, &file);
    match crate::run_program(&mir) {
        Ok(output) => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
        Err(error) => Err(error.to_string()),
    }
}

fn expect_clean(name: &str, body: &str) {
    match run_std(name, body) {
        Ok(output) => assert_eq!(output.trim(), "0", "{name}: {output}"),
        Err(error) => panic!("{name}: {error}"),
    }
}

#[test]
fn packet_parsers_survive_random_buffers() {
    expect_clean(
        "packet.bplus",
        r"
fn main() {
    let raw = mem_alloc_zeroed(4096)
    if raw == 0 {
        print_i64(-1)
        return
    }
    let p: *u8 = raw as *u8
    var seed: i64 = 12345
    var bad: i64 = 0
    for iter in 0..1000 {
        let len = (iter % 64) + 1
        for i in 0..len {
            seed = (seed * 1103515245 + 12345) & 2147483647
            p[i] = ((seed >> 16) & 255) as u8
        }
        let valid = packet_ipv4_valid(p, len)
        let protocol = packet_ipv4_protocol(p, len)
        let l4 = packet_ipv4_l4_offset(p, len)
        let tcp = packet_tcp_dport(p, len)
        let udp = packet_udp_dport(p, len)
        let payload = packet_tcp_payload_offset(p, len)
        let sum = packet_sum32(p, len)
        if protocol < -1 || protocol > 255 {
            bad += 1
        }
        if l4 < -1 || l4 > 1048576 {
            bad += 1
        }
        if tcp < -1 || tcp > 65535 {
            bad += 1
        }
        if udp < -1 || udp > 65535 {
            bad += 1
        }
        if payload < -1 || payload > 1048576 {
            bad += 1
        }
        if sum < -1 {
            bad += 1
        }
        if valid {
            bad += 0
        }
    }
    print_i64(bad)
}
",
    );
}

#[test]
fn json_parsers_survive_random_text_and_deep_nesting() {
    expect_clean(
        "json.bplus",
        r#"
fn main() {
    let raw = mem_alloc_zeroed(4096)
    if raw == 0 {
        print_i64(-1)
        return
    }
    let p: *u8 = raw as *u8
    var seed: i64 = 98765
    var bad: i64 = 0
    for iter in 0..1000 {
        let len = (iter % 96) + 1
        for i in 0..len {
            seed = (seed * 1103515245 + 12345) & 2147483647
            p[i] = ((seed >> 16) & 255) as u8
        }
        p[len] = 0 as u8
        let text: string = raw as string
        let valid = json_valid(text)
        let has = json_has_key(text, "x")
        let found = json_find_value(text, "x")
        let value = json_get_string(text, "x")
        let number = json_get_i64(text, "x")
        let flag = json_get_bool(text, "x")
        if strlen(value) > 4096 {
            bad += 1
        }
        if found < -1 || found > 4096 {
            bad += 1
        }
        if number < 0 && number != -1 && number != -9223372036854775807 {
            bad += 0
        }
        if has {
            bad += 0
        }
        if flag {
            bad += 0
        }
        if valid {
            bad += 0
        }
    }
    for i in 0..2000 {
        p[i] = 91 as u8
    }
    p[2000] = 0 as u8
    let deep: string = raw as string
    if json_valid(deep) {
        bad += 1
    }
    print_i64(bad)
}
"#,
    );
}

#[test]
fn tls_parsers_survive_random_hex_strings() {
    expect_clean(
        "tls.bplus",
        r"
fn main() {
    let raw = mem_alloc_zeroed(4096)
    if raw == 0 {
        print_i64(-1)
        return
    }
    let p: *u8 = raw as *u8
    var seed: i64 = 424242
    var bad: i64 = 0
    for iter in 0..1000 {
        let len = (iter % 128) + 1
        for i in 0..len {
            seed = (seed * 1103515245 + 12345) & 2147483647
            p[i] = ((seed >> 16) & 255) as u8
        }
        p[len] = 0 as u8
        let text: string = raw as string
        let valid = tls_record_valid(text)
        let kind = tls_record_type(text)
        let size = tls_record_length(text)
        let payload = tls_record_payload_hex(text)
        let handshake = tls_handshake_type(text)
        let handshake_size = tls_handshake_length(text)
        let mac = tls_hmac_hex(text, text)
        let prk = tls_hkdf_extract_hex(text, text)
        let expanded = tls_hkdf_expand_hex(text, text, 32)
        if kind < -1 || kind > 255 {
            bad += 1
        }
        if size < -1 || size > 1048576 {
            bad += 1
        }
        if handshake < -1 || handshake > 255 {
            bad += 1
        }
        if handshake_size < -1 || handshake_size > 1048576 {
            bad += 1
        }
        if strlen(payload) > 4096 || strlen(mac) > 4096 {
            bad += 1
        }
        if strlen(prk) > 4096 || strlen(expanded) > 4096 {
            bad += 1
        }
        if valid {
            bad += 0
        }
    }
    print_i64(bad)
}
",
    );
}

#[test]
fn http_parsers_survive_random_requests_and_responses() {
    expect_clean(
        "http.bplus",
        r#"
fn main() {
    let raw = mem_alloc_zeroed(4096)
    if raw == 0 {
        print_i64(-1)
        return
    }
    let p: *u8 = raw as *u8
    var seed: i64 = 13579
    var bad: i64 = 0
    for iter in 0..1000 {
        let len = (iter % 128) + 1
        for i in 0..len {
            seed = (seed * 1103515245 + 12345) & 2147483647
            p[i] = ((seed >> 16) & 255) as u8
        }
        p[len] = 0 as u8
        let text: string = raw as string
        let method = http_method(text)
        let path = http_request_path(text)
        let header = http_header_value(text, "host")
        let payload = http_body(text)
        let code = http_status_code(text)
        let status = http_status_text(iter % 600)
        if strlen(method) > 64 || strlen(path) > 4096 {
            bad += 1
        }
        if strlen(header) > 4096 || strlen(payload) > 1048576 {
            bad += 1
        }
        if strlen(status) > 64 {
            bad += 1
        }
        if code < -1 || code > 999 {
            bad += 1
        }
    }
    print_i64(bad)
}
"#,
    );
}

#[test]
fn recursive_vm_calls_stop_at_the_depth_limit() {
    let source = "fn rec(n: i64) -> i64 { return rec(n + 1) } fn main() { print_i64(rec(0)) }";
    let mir = lower_source(source, "depth.bplus");
    match crate::run_program(&mir) {
        Ok(_) => panic!("expected a depth error"),
        Err(error) => assert!(error.to_string().contains("call depth limit"), "{error}"),
    }
}
