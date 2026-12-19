use crate::cursor::Cursor;
use crate::keyword::lookup_keyword;
use crate::literal::{
    scan_byte_literal, scan_byte_string_literal, scan_char_literal, scan_number,
    scan_string_literal,
};
use crate::token::Token;
use crate::token_kind::TokenKind;

#[derive(Clone, Debug)]
pub struct Lexer<'source> {
    source: &'source str,
    cursor: Cursor<'source>,
    file_id: u32,
    tokens: Vec<Token>,
}

impl<'source> Lexer<'source> {
    #[must_use]
    pub const fn new(source: &'source str, file_id: u32) -> Self {
        Self {
            source,
            cursor: Cursor::new(source),
            file_id,
            tokens: Vec::new(),
        }
    }

    #[must_use]
    pub const fn file_id(&self) -> u32 {
        self.file_id
    }

    #[must_use]
    pub fn lex(mut self) -> Vec<Token> {
        while !self.cursor.is_eof() {
            self.cursor.skip_whitespace();
            if self.cursor.is_eof() {
                break;
            }
            let token = self.next_token();
            let is_eof = token.kind() == TokenKind::Eof;
            self.tokens.push(token);
            if is_eof {
                break;
            }
        }
        if self.tokens.last().map(|token| token.kind()) != Some(TokenKind::Eof) {
            let end = self.position_u32();
            self.tokens.push(Token::new(TokenKind::Eof, end, end));
        }
        self.tokens
    }

    #[must_use]
    pub fn next_token(&mut self) -> Token {
        self.cursor.skip_whitespace();
        let start = self.position_u32();
        let Some(first) = self.cursor.peek() else {
            return Token::new(TokenKind::Eof, start, start);
        };
        if let Some(token) = self.scan_comment(first, start) {
            return token;
        }
        if let Some(token) = self.scan_literal(first, start) {
            return token;
        }
        if first.is_ascii_alphabetic() || first == b'_' || first >= 0x80 {
            return self.scan_identifier(start);
        }
        self.scan_punctuation(start)
    }

    fn scan_comment(&mut self, first: u8, start: u32) -> Option<Token> {
        let second = self.cursor.peek_ahead(1);
        let (kind, skip) = match (first, second) {
            (b'/', Some(b'/')) | (b'-', Some(b'-')) => (TokenKind::LineComment, false),
            (b'/', Some(b'*')) => (TokenKind::BlockComment, false),
            (b'@', Some(b'/')) => (TokenKind::DocCommentSingle, true),
            (b'@', Some(b'*')) => (TokenKind::DocCommentMulti, true),
            _ => return None,
        };
        if skip {
            self.cursor.set_position(self.cursor.position() + 2);
        }
        if matches!(kind, TokenKind::LineComment | TokenKind::DocCommentSingle) {
            self.cursor.skip_line_comment();
        } else {
            self.cursor.skip_block_comment();
        }
        Some(self.make_token(kind, start))
    }

    fn scan_literal(&mut self, first: u8, start: u32) -> Option<Token> {
        if first == b'"' {
            if self.cursor.peek_ahead(1) == Some(b'"') && self.cursor.peek_ahead(2) == Some(b'"') {
                return Some(self.scan_multiline_string(start));
            }
            let literal = scan_string_literal(&mut self.cursor);
            return Some(self.literal_or_error(literal, start));
        }
        if first == b'b' && self.cursor.peek_ahead(1) == Some(b'"') {
            let literal = scan_byte_string_literal(&mut self.cursor);
            return Some(self.literal_or_error(literal, start));
        }
        if first == b'\'' {
            let literal = scan_char_literal(&mut self.cursor);
            return Some(self.literal_or_error(literal, start));
        }
        if first == b'b' && self.cursor.peek_ahead(1) == Some(b'\'') {
            let literal = scan_byte_literal(&mut self.cursor);
            return Some(self.literal_or_error(literal, start));
        }
        if first.is_ascii_digit() {
            let literal = scan_number(&mut self.cursor)?;
            return Some(self.make_token(literal.kind(), start));
        }
        None
    }

    fn literal_or_error(&self, literal: Option<crate::literal::LiteralToken>, start: u32) -> Token {
        literal.map_or_else(
            || self.make_token(TokenKind::ErrorToken, start),
            |token| self.make_token(token.kind(), start),
        )
    }

    fn scan_identifier(&mut self, start: u32) -> Token {
        while self.cursor.is_alphanumeric() {
            self.cursor.set_position(self.cursor.position() + 1);
        }
        let text = self.slice(start);
        lookup_keyword(text).map_or_else(
            || self.make_token(TokenKind::Identifier, start),
            |keyword| self.make_token(keyword, start),
        )
    }

    fn scan_multiline_string(&mut self, start: u32) -> Token {
        self.cursor.set_position(self.cursor.position() + 2);
        while !self.cursor.is_eof() {
            if self.cursor.peek() == Some(b'"') && self.cursor.peek_ahead(1) == Some(b'"') {
                self.cursor.set_position(self.cursor.position() + 2);
                if self.cursor.peek() == Some(b'"') {
                    self.cursor.set_position(self.cursor.position() + 1);
                    return self.make_token(TokenKind::StringLiteral, start);
                }
            } else {
                self.cursor.set_position(self.cursor.position() + 1);
            }
        }
        self.make_token(TokenKind::ErrorToken, start)
    }

    pub(crate) fn bump(&mut self) {
        self.cursor.set_position(self.cursor.position() + 1);
    }

    pub(crate) fn peek(&self) -> Option<u8> {
        self.cursor.peek()
    }

    pub(crate) fn is_digit(&self) -> bool {
        self.cursor.is_digit()
    }

    pub(crate) fn make_token(&self, kind: TokenKind, start: u32) -> Token {
        Token::new(kind, start, self.position_u32())
    }

    fn position_u32(&self) -> u32 {
        u32::try_from(self.cursor.position()).unwrap_or(u32::MAX)
    }

    fn slice(&self, start: u32) -> &'source str {
        let start_index = usize::try_from(start).unwrap_or(usize::MAX);
        self.source
            .get(start_index..self.cursor.position())
            .unwrap_or("")
    }
}
