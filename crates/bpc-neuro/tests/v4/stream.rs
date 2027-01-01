use super::support::{check_baseline, check_seed_source};
use bpc_neuro::neuro_agent::{AgentTask, QualityPolicy};
use bpc_neuro::verify_pool::CodeLanguage;

pub const REFERENCE_STREAM: &str = r#"fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8u32 {
            let mask = 0_u32.wrapping_sub(crc & 1);
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn byte_at(stream: &[u8], index: usize) -> u8 {
    stream.get(index).copied().unwrap_or(0)
}

pub fn __FN__<'a>(stream: &'a [u8]) -> Option<(&'a [u8], usize)> {
    let mut position = 0usize;
    while position.saturating_add(10) <= stream.len() {
        let magic = stream.get(position..).map_or(false, |rest| rest.starts_with(b"BPCF"));
        if magic {
            let length = usize::from(u16::from_be_bytes([byte_at(stream, position + 4), byte_at(stream, position + 5)]));
            let total = 10usize.saturating_add(length);
            if position.saturating_add(total) <= stream.len() {
                let start = position + 6;
                let end = start + length;
                if let Some(payload) = stream.get(start..end) {
                    let stored = u32::from_be_bytes([
                        byte_at(stream, end),
                        byte_at(stream, end + 1),
                        byte_at(stream, end + 2),
                        byte_at(stream, end + 3),
                    ]);
                    if crc32(payload) == stored {
                        return Some((payload, position + total));
                    }
                }
            }
        }
        position += 1;
    }
    None
}
"#;

pub const TEST_STREAM: &str = r#"#[cfg(test)]
mod __bpc_v4_stream_tests {
    use super::*;

    const SEED: u64 = __SEED__;

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *state
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffff_u32;
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8u32 {
                let mask = 0_u32.wrapping_sub(crc & 1);
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }

    fn push_frame(stream: &mut Vec<u8>, payload: &[u8], corrupt: bool) {
        stream.extend_from_slice(b"BPCF");
        stream.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        stream.extend_from_slice(payload);
        let mut crc = crc32(payload);
        if corrupt {
            crc ^= 1;
        }
        stream.extend_from_slice(&crc.to_be_bytes());
    }

    #[test]
    fn fragmented_stream_resync_crc_and_zero_copy() {
        let mut state = SEED;
        let mut stream = Vec::new();
        stream.extend_from_slice(b"\x00\x11\xfe");
        let mut records: Vec<(Vec<u8>, usize, usize)> = Vec::new();
        for index in 0..4usize {
            stream.extend_from_slice(b"\x00\x11");
            let len = ((next(&mut state) % 24) as usize) + index;
            let mut payload = Vec::new();
            for _ in 0..len {
                payload.push((next(&mut state) & 255) as u8);
            }
            if index == 1 {
                push_frame(&mut stream, &payload, true);
                stream.extend_from_slice(b"\xaa\xbb");
            }
            stream.extend_from_slice(b"\xaa\xbb");
            let payload_pos = stream.len() + 6;
            push_frame(&mut stream, &payload, false);
            let end = stream.len();
            records.push((payload, payload_pos, end));
        }
        let mut cursor = 0usize;
        for (payload, payload_pos, record_end) in &records {
            let mut end = cursor;
            let mut found = 0usize;
            while end < stream.len() {
                let width = 1 + ((next(&mut state) % 3) as usize);
                end = (end + width).min(stream.len());
                let slice = &stream[cursor..end];
                if let Some((parsed, consumed)) = __FN__(slice) {
                    assert_eq!(parsed, payload.as_slice());
                    assert_eq!(consumed, *record_end - cursor);
                    assert_eq!(parsed.as_ptr(), stream.as_ptr().wrapping_add(*payload_pos));
                    found = consumed;
                    break;
                }
            }
            assert!(found > 0, "frame was not found in fragmented stream");
            cursor += found;
            assert_eq!(cursor, *record_end);
        }
        assert_eq!(cursor, stream.len());
        assert_eq!(__FN__(&stream[cursor..]), None);
    }

    #[test]
    fn rejects_truncated_and_bad_crc_frames() {
        let payload = b"resilient-frame";
        let mut frame = Vec::new();
        push_frame(&mut frame, payload, false);
        for cut in 0..frame.len() {
            assert_eq!(__FN__(&frame[..cut]), None);
        }
        let mut corrupt = Vec::new();
        push_frame(&mut corrupt, payload, true);
        assert_eq!(__FN__(&corrupt), None);
        let mut empty = Vec::new();
        push_frame(&mut empty, b"", false);
        let parsed = __FN__(&empty);
        assert!(parsed.is_some());
        if let Some((slice, consumed)) = parsed {
            assert!(slice.is_empty());
            assert_eq!(consumed, empty.len());
        }
        assert_eq!(__FN__(b"no magic here"), None);
    }
}
"#;

pub fn task(seed: u64) -> (AgentTask, String) {
    let fn_name = format!("next_frame_{seed:016x}");
    let signature = format!("pub fn {fn_name}<'a>(stream: &'a [u8]) -> Option<(&'a [u8], usize)>");
    let source = REFERENCE_STREAM.replace("__FN__", &fn_name);
    let tests = TEST_STREAM
        .replace("__FN__", &fn_name)
        .replace("__SEED__", &format!("{seed}_u64"));
    let task = AgentTask::new(CodeLanguage::Rust, "src/v4_stream.rs", &signature)
        .with_test(&tests)
        .with_prompt(
            "resilient framed stream parser without allocation: scan for magic BPCF, two byte big endian payload length, payload bytes, four byte big endian IEEE CRC32 of payload, skip garbage and bad crc by one byte until a valid frame, return borrowed payload slice and consumed bytes from start",
        )
        .with_quality(QualityPolicy::no_alloc());
    (task, source)
}

pub fn verify_oracles(seed: u64) {
    let (task, source) = task(seed);
    assert!(
        check_seed_source(&task, &source, "v4-stream-reference"),
        "reference framed stream oracle rejected"
    );
    let broken = source.replace("if crc32(payload) == stored {", "if true {");
    assert!(
        !check_seed_source(&task, &broken, "v4-stream-broken"),
        "broken framed stream oracle must fail"
    );
}

pub fn run(seed: u64) -> (bool, String) {
    verify_oracles(seed);
    let (task, _) = task(seed);
    let origin = check_baseline(&task, "v4-framed-stream", seed);
    (!origin.is_empty(), origin)
}
