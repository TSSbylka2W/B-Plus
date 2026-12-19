use crate::cursor::Cursor;
use crate::token_kind::TokenKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiteralToken {
    kind: TokenKind,
    length: u32,
}

impl LiteralToken {
    #[must_use]
    pub const fn kind(self) -> TokenKind {
        self.kind
    }

    #[must_use]
    pub const fn length(self) -> u32 {
        self.length
    }
}

pub fn scan_number(cursor: &mut Cursor<'_>) -> Option<LiteralToken> {
    let start = cursor.position();
    let mut is_float = false;
    if cursor.peek() == Some(b'0') {
        match cursor.peek_ahead(1) {
            Some(b'x' | b'X') => {
                cursor.set_position(cursor.position() + 2);
                scan_hex_digits(cursor);
            }
            Some(b'b' | b'B') => {
                cursor.set_position(cursor.position() + 2);
                scan_binary_digits(cursor);
            }
            Some(b'o' | b'O') => {
                cursor.set_position(cursor.position() + 2);
                scan_octal_digits(cursor);
            }
            _ => scan_decimal_digits(cursor),
        }
    } else {
        scan_decimal_digits(cursor);
    }
    if cursor.peek() == Some(b'.') && cursor.peek_ahead(1) != Some(b'.') {
        is_float = true;
        cursor.set_position(cursor.position() + 1);
        scan_decimal_digits(cursor);
    }
    if matches!(cursor.peek(), Some(b'e' | b'E')) {
        is_float = true;
        cursor.set_position(cursor.position() + 1);
        if matches!(cursor.peek(), Some(b'+' | b'-')) {
            cursor.set_position(cursor.position() + 1);
        }
        scan_decimal_digits(cursor);
    }
    if cursor.is_alpha() {
        while cursor.is_alphanumeric() {
            cursor.set_position(cursor.position() + 1);
        }
    }
    let length = delta_u32(cursor, start);
    if length == 0 {
        return None;
    }
    let kind = if is_float {
        TokenKind::FloatLiteral
    } else {
        TokenKind::IntLiteral
    };
    Some(LiteralToken { kind, length })
}

pub fn scan_string_literal(cursor: &mut Cursor<'_>) -> Option<LiteralToken> {
    scan_quoted(cursor, 0, b'"', TokenKind::StringLiteral)
}

pub fn scan_byte_string_literal(cursor: &mut Cursor<'_>) -> Option<LiteralToken> {
    if cursor.peek() != Some(b'b') || cursor.peek_ahead(1) != Some(b'"') {
        return None;
    }
    scan_quoted(cursor, 1, b'"', TokenKind::ByteStringLiteral)
}

pub fn scan_char_literal(cursor: &mut Cursor<'_>) -> Option<LiteralToken> {
    scan_single_quoted(cursor, 0, TokenKind::CharLiteral)
}

pub fn scan_byte_literal(cursor: &mut Cursor<'_>) -> Option<LiteralToken> {
    if cursor.peek() != Some(b'b') || cursor.peek_ahead(1) != Some(b'\'') {
        return None;
    }
    scan_single_quoted(cursor, 1, TokenKind::ByteLiteral)
}

fn scan_quoted(
    cursor: &mut Cursor<'_>,
    prefix_length: usize,
    quote: u8,
    kind: TokenKind,
) -> Option<LiteralToken> {
    let start = cursor.position();
    let quote_index = start.checked_add(prefix_length)?;
    if cursor.source_slice().get(quote_index) != Some(&quote) {
        return None;
    }
    cursor.set_position(quote_index + 1);
    while let Some(byte) = cursor.peek() {
        match byte {
            b'\n' | b'\r' => return None,
            b'\\' => {
                cursor.set_position(cursor.position() + 1);
                if cursor.peek().is_some() {
                    cursor.set_position(cursor.position() + 1);
                }
            }
            current if current == quote => {
                cursor.set_position(cursor.position() + 1);
                return Some(LiteralToken {
                    kind,
                    length: delta_u32(cursor, start),
                });
            }
            _ => cursor.set_position(cursor.position() + 1),
        }
    }
    None
}

fn scan_single_quoted(
    cursor: &mut Cursor<'_>,
    prefix_length: usize,
    kind: TokenKind,
) -> Option<LiteralToken> {
    let start = cursor.position();
    let quote_index = start.checked_add(prefix_length)?;
    let quote = *cursor.source_slice().get(quote_index)?;
    if quote != b'\'' {
        return None;
    }
    cursor.set_position(quote_index + 1);
    let byte = cursor.peek()?;
    if byte == b'\'' {
        return None;
    }
    cursor.set_position(cursor.position() + 1);
    if byte == b'\\' && cursor.peek().is_some() {
        cursor.set_position(cursor.position() + 1);
    }
    if cursor.peek() != Some(b'\'') {
        return None;
    }
    cursor.set_position(cursor.position() + 1);
    Some(LiteralToken {
        kind,
        length: delta_u32(cursor, start),
    })
}

fn scan_decimal_digits(cursor: &mut Cursor<'_>) {
    while cursor
        .peek()
        .is_some_and(|byte| byte.is_ascii_digit() || byte == b'_')
    {
        cursor.set_position(cursor.position() + 1);
    }
}

fn scan_hex_digits(cursor: &mut Cursor<'_>) {
    while cursor
        .peek()
        .is_some_and(|byte| byte.is_ascii_hexdigit() || byte == b'_')
    {
        cursor.set_position(cursor.position() + 1);
    }
}

fn scan_binary_digits(cursor: &mut Cursor<'_>) {
    while cursor
        .peek()
        .is_some_and(|byte| byte == b'0' || byte == b'1' || byte == b'_')
    {
        cursor.set_position(cursor.position() + 1);
    }
}

fn scan_octal_digits(cursor: &mut Cursor<'_>) {
    while cursor
        .peek()
        .is_some_and(|byte| matches!(byte, b'0'..=b'7' | b'_'))
    {
        cursor.set_position(cursor.position() + 1);
    }
}

fn delta_u32(cursor: &Cursor<'_>, start: usize) -> u32 {
    u32::try_from(cursor.position().saturating_sub(start)).unwrap_or(u32::MAX)
}
