#[derive(Clone, Debug)]
pub struct Cursor<'source> {
    source: &'source [u8],
    position: usize,
}

impl<'source> Cursor<'source> {
    #[must_use]
    pub const fn new(source: &'source str) -> Self {
        Self {
            source: source.as_bytes(),
            position: 0,
        }
    }

    #[must_use]
    pub const fn position(&self) -> usize {
        self.position
    }

    pub const fn set_position(&mut self, position: usize) {
        self.position = position;
    }

    #[must_use]
    pub const fn source_slice(&self) -> &'source [u8] {
        self.source
    }

    #[must_use]
    pub const fn is_eof(&self) -> bool {
        self.position >= self.source.len()
    }

    #[must_use]
    pub fn peek(&self) -> Option<u8> {
        self.source.get(self.position).copied()
    }

    #[must_use]
    pub fn peek_ahead(&self, distance: usize) -> Option<u8> {
        let index = self.position.checked_add(distance)?;
        self.source.get(index).copied()
    }

    pub fn advance(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.position += 1;
        Some(byte)
    }

    pub fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r')) {
            self.position += 1;
        }
    }

    pub fn skip_line_comment(&mut self) {
        while let Some(byte) = self.peek() {
            if byte == b'\n' {
                break;
            }
            self.position += 1;
        }
    }

    pub fn skip_block_comment(&mut self) {
        if self.peek() == Some(b'/') && self.peek_ahead(1) == Some(b'*') {
            self.position += 2;
        }
        let mut depth = 1_u32;
        while depth > 0 {
            let Some(byte) = self.peek() else {
                break;
            };
            if byte == b'/' && self.peek_ahead(1) == Some(b'*') {
                depth = depth.saturating_add(1);
                self.position += 2;
            } else if byte == b'*' && self.peek_ahead(1) == Some(b'/') {
                depth = depth.saturating_sub(1);
                self.position += 2;
            } else {
                self.position += 1;
            }
        }
    }

    #[must_use]
    pub fn is_digit(&self) -> bool {
        self.peek().is_some_and(|byte| byte.is_ascii_digit())
    }

    #[must_use]
    pub fn is_alpha(&self) -> bool {
        self.peek()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80)
    }

    #[must_use]
    pub fn is_alphanumeric(&self) -> bool {
        self.peek()
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80)
    }
}
