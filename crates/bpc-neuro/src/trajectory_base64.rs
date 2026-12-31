const ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn symbol(index: u32) -> Option<u8> {
    let slot = usize::try_from(index).ok()?;
    ALPHABET.get(slot).copied()
}

fn value(byte: u8) -> Option<u32> {
    let found = ALPHABET.iter().position(|symbol| *symbol == byte)?;
    u32::try_from(found).ok()
}

pub fn encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().saturating_mul(4) / 3 + 4);
    for chunk in data.chunks(3) {
        let first = chunk.first().copied().map_or(0, u32::from);
        let second = chunk.get(1).copied().map_or(0, u32::from);
        let third = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (first << 16) | (second << 8) | third;
        let symbols = match chunk.len() {
            1 => 2,
            2 => 3,
            _ => 4,
        };
        for shift in [18_u32, 12, 6, 0].iter().take(symbols) {
            if let Some(byte) = symbol((triple >> shift) & 63) {
                out.push(char::from(byte));
            }
        }
    }
    out
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    if text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len().saturating_mul(3) / 4 + 3);
    let mut buffer = 0_u32;
    let mut bits = 0_u32;
    for byte in text.bytes() {
        let part = value(byte)?;
        buffer = (buffer << 6) | part;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            let decoded = u8::try_from((buffer >> bits) & 0xff).ok()?;
            out.push(decoded);
        }
    }
    if bits >= 6 {
        return None;
    }
    Some(out)
}
