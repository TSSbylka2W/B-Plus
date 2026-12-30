#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TokenClass {
    BaseByte,
    Special,
    Pad,
    Cyrillic,
    AsciiCode,
    AsciiLetter,
    Raw,
    Other,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ClassCounts {
    pub base: usize,
    pub special: usize,
    pub cyrillic: usize,
    pub ascii_code: usize,
    pub ascii_letter: usize,
    pub raw: usize,
    pub other: usize,
}

#[derive(Clone, Debug)]
pub struct TokenCodec {
    decode: [u16; 512],
}

impl Default for TokenCodec {
    fn default() -> Self {
        Self::new()
    }
}

impl TokenCodec {
    pub fn new() -> Self {
        let mut decode = [u16::MAX; 512];
        let mut next = 256_u32;
        for byte in 0_u16..=255 {
            let direct = (33..=126).contains(&byte)
                || (161..=172).contains(&byte)
                || (174..=255).contains(&byte);
            let code = if direct {
                u32::from(byte)
            } else {
                let assigned = next;
                next += 1;
                assigned
            };
            if let Ok(index) = usize::try_from(code)
                && index < decode.len()
            {
                decode[index] = byte;
            }
        }
        Self { decode }
    }

    pub fn raw_bytes(&self, token: &str) -> Option<Vec<u8>> {
        let mut bytes = Vec::with_capacity(token.len());
        for ch in token.chars() {
            let index = usize::try_from(u32::from(ch)).ok()?;
            let byte = *self.decode.get(index)?;
            if byte == u16::MAX {
                return None;
            }
            bytes.push(u8::try_from(byte).ok()?);
        }
        Some(bytes)
    }

    pub fn decoded_text(&self, token: &str) -> Option<String> {
        String::from_utf8(self.raw_bytes(token)?).ok()
    }

    pub fn classify(&self, index: usize, token: &str, token_type: i32) -> TokenClass {
        if token_type == 3 || token_type == 4 {
            return TokenClass::Special;
        }
        if index < 256 && token_type == 1 {
            return TokenClass::BaseByte;
        }
        if token_type != 1 {
            return TokenClass::Pad;
        }
        let Some(bytes) = self.raw_bytes(token) else {
            return TokenClass::Other;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            return TokenClass::Raw;
        };
        if text.is_ascii() {
            if text.chars().any(|ch| ch.is_ascii_alphabetic()) {
                return TokenClass::AsciiLetter;
            }
            return TokenClass::AsciiCode;
        }
        let cyrillic_only = text
            .chars()
            .all(|ch| ch.is_ascii() || ('\u{0400}'..='\u{052f}').contains(&ch));
        if cyrillic_only {
            return TokenClass::Cyrillic;
        }
        TokenClass::Other
    }
}
