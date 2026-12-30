pub const REFERENCE_TLV: &str = r"pub fn __FN__(data: &[u8]) -> Option<u64> {
    parse_packet(data, 0)
}

fn parse_packet(data: &[u8], depth: usize) -> Option<u64> {
    if depth > 4 {
        return None;
    }
    let mut pos = 0usize;
    let mut hash: u64 = 0xcbf29ce484222325;
    while pos < data.len() {
        let tag_lo = *data.get(pos)?;
        let tag_hi = *data.get(pos.checked_add(1)?)?;
        let tag = u16::from_le_bytes([tag_lo, tag_hi]);
        pos = pos.checked_add(2)?;
        let (len, used) = read_varint(data.get(pos..)?)?;
        pos = pos.checked_add(used)?;
        let length = usize::try_from(len).ok()?;
        let end = pos.checked_add(length)?;
        let value = data.get(pos..end)?;
        pos = end;
        hash = mix(hash, u64::from(tag));
        if tag & 3 == 0 {
            let nested = parse_packet(value, depth + 1)?;
            hash = mix(hash, nested);
        } else if tag & 3 == 1 {
            let (raw, consumed) = read_varint(value)?;
            if consumed != value.len() {
                return None;
            }
            let signed = zigzag_decode(raw);
            hash = mix(hash, signed as u64);
        } else {
            for &byte in value {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
            hash = mix(hash, u64::try_from(value.len()).ok()?);
        }
    }
    Some(hash)
}

fn mix(hash: u64, value: u64) -> u64 {
    (hash ^ value).wrapping_mul(0x100000001b3)
}

fn read_varint(bytes: &[u8]) -> Option<(u64, usize)> {
    let mut value: u64 = 0;
    let mut shift = 0u32;
    let mut used = 0usize;
    while used < 10 {
        let byte = *bytes.get(used)?;
        used += 1;
        let low = u64::from(byte & 0x7f);
        if shift == 63 && low > 1 {
            return None;
        }
        value |= low.checked_shl(shift)?;
        if byte & 0x80 == 0 {
            if used > 1 && byte == 0 {
                return None;
            }
            return Some((value, used));
        }
        shift += 7;
    }
    None
}

fn zigzag_decode(value: u64) -> i64 {
    ((value >> 1) as i64) ^ -((value & 1) as i64)
}
";

pub const TEST_TLV: &str = r#"#[cfg(test)]
mod __bpc_v2_tlv_tests {
    use super::*;
    use std::collections::BTreeMap;

    fn mix(hash: u64, value: u64) -> u64 {
        (hash ^ value).wrapping_mul(0x100000001b3)
    }

    fn read_varint(bytes: &[u8]) -> Option<(u64, usize)> {
        let mut value: u64 = 0;
        let mut shift = 0u32;
        let mut used = 0usize;
        while used < 10 {
            let byte = *bytes.get(used)?;
            used += 1;
            let low = u64::from(byte & 0x7f);
            if shift == 63 && low > 1 {
                return None;
            }
            value |= low.checked_shl(shift)?;
            if byte & 0x80 == 0 {
                if used > 1 && byte == 0 {
                    return None;
                }
                return Some((value, used));
            }
            shift += 7;
        }
        None
    }

    fn zigzag_decode(value: u64) -> i64 {
        ((value >> 1) as i64) ^ -((value & 1) as i64)
    }

    fn reference_packet(data: &[u8], depth: usize) -> Option<u64> {
        if depth > 4 {
            return None;
        }
        let mut pos = 0usize;
        let mut hash: u64 = 0xcbf29ce484222325;
        while pos < data.len() {
            let lo = *data.get(pos)?;
            let hi = *data.get(pos.checked_add(1)?)?;
            let tag = u16::from_le_bytes([lo, hi]);
            pos = pos.checked_add(2)?;
            let (len, used) = read_varint(data.get(pos..)?)?;
            pos = pos.checked_add(used)?;
            let length = usize::try_from(len).ok()?;
            let end = pos.checked_add(length)?;
            let value = data.get(pos..end)?;
            pos = end;
            hash = mix(hash, u64::from(tag));
            if tag & 3 == 0 {
                hash = mix(hash, reference_packet(value, depth + 1)?);
            } else if tag & 3 == 1 {
                let (raw, consumed) = read_varint(value)?;
                if consumed != value.len() {
                    return None;
                }
                hash = mix(hash, zigzag_decode(raw) as u64);
            } else {
                for &byte in value {
                    hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
                }
                hash = mix(hash, u64::try_from(value.len()).ok()?);
            }
        }
        Some(hash)
    }

    fn reference_digest(data: &[u8]) -> Option<u64> {
        reference_packet(data, 0)
    }

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *state
    }

    fn push_varint(out: &mut Vec<u8>, mut value: u64) {
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    fn push_tlv(out: &mut Vec<u8>, tag: u16, value: &[u8]) {
        out.extend_from_slice(&tag.to_le_bytes());
        push_varint(out, value.len() as u64);
        out.extend_from_slice(value);
    }

    fn gen_packet(state: &mut u64, depth: usize, out: &mut Vec<u8>) {
        let records = next(state) % 4;
        for _ in 0..records {
            let raw_tag = (next(state) % 64) as u16;
            let tag = (raw_tag & !3) | ((next(state) % 4) as u16);
            let kind = tag & 3;
            let mut value = Vec::new();
            if kind == 0 && depth < 3 {
                gen_packet(state, depth + 1, &mut value);
            } else if kind == 1 {
                let signed = match next(state) % 8 {
                    0 => i64::MAX,
                    1 => i64::MIN,
                    2 => 0,
                    _ => ((next(state) % 200001) as i64) - 100000,
                };
                let zz = ((signed as u64) << 1) ^ ((signed >> 63) as u64);
                push_varint(&mut value, zz);
            } else {
                let len = next(state) % 12;
                for _ in 0..len {
                    value.push((next(state) & 0xff) as u8);
                }
            }
            push_tlv(out, tag, &value);
        }
    }

    fn mutate(state: &mut u64, packet: &mut Vec<u8>) {
        if packet.is_empty() {
            return;
        }
        match next(state) % 4 {
            0 => {
                let len = usize::try_from(next(state) % (packet.len() as u64 + 1)).unwrap_or(0);
                packet.truncate(len);
            }
            1 => {
                let idx = usize::try_from(next(state) % packet.len() as u64).unwrap_or(0);
                packet[idx] ^= 1 << (next(state) % 8);
            }
            2 => packet.push(0x80),
            _ => {
                let idx = usize::try_from(next(state) % packet.len() as u64).unwrap_or(0);
                packet[idx] = 0xff;
            }
        }
    }

    #[test]
    fn fuzz_random_schema_10000() {
        let mut state: u64 = __SEED__;
        for case in 0..10_000_u32 {
            let mut packet = Vec::new();
            gen_packet(&mut state, 0, &mut packet);
            if case % 5 == 0 {
                mutate(&mut state, &mut packet);
            }
            let expected = reference_digest(&packet);
            let actual = __FN__(&packet);
            assert_eq!(actual, expected, "case {case} packet={packet:?}");
        }
    }

    #[test]
    fn boundary_cases() {
        assert_eq!(__FN__(&[]), Some(0xcbf29ce484222325));
        assert_eq!(__FN__(&[0x01]), None);
        assert_eq!(__FN__(&[0x01, 0x00, 0x80]), None);
        assert_eq!(__FN__(&[0x01, 0x00, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80]), None);
        let mut nested = Vec::new();
        for depth in 0..8_u16 {
            let mut next = Vec::new();
            push_tlv(&mut next, (depth << 2) | 0, &nested);
            nested = next;
        }
        assert_eq!(__FN__(&nested), reference_digest(&nested));
        let mut map = BTreeMap::new();
        map.insert(1_u8, __FN__(&[]));
        assert_eq!(map.len(), 1);
    }
}
"#;
