use crate::lexer::Lexer;
use crate::token::Token;
use crate::token_kind::TokenKind;

impl Lexer<'_> {
    pub(crate) fn scan_punctuation(&mut self, start: u32) -> Token {
        let Some(byte) = self.advance() else {
            return Token::new(TokenKind::Eof, start, start);
        };
        let kind = self.punctuation_kind(byte);
        self.make_token(kind, start)
    }

    fn advance(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.bump();
        Some(byte)
    }

    fn punctuation_kind(&mut self, byte: u8) -> TokenKind {
        let next = self.peek();
        match byte {
            b'(' => TokenKind::LParen,
            b')' => TokenKind::RParen,
            b'{' => TokenKind::LBrace,
            b'}' => TokenKind::RBrace,
            b'[' => TokenKind::LBracket,
            b']' => TokenKind::RBracket,
            b';' => TokenKind::Semicolon,
            b',' => TokenKind::Comma,
            b'.' => self.dot_kind(),
            b':' => self.two_char(next, b':', TokenKind::ColonColon, TokenKind::Colon),
            b'=' => match next {
                Some(b'=') => {
                    self.bump();
                    TokenKind::EqEq
                }
                Some(b'>') => {
                    self.bump();
                    TokenKind::FatArrow
                }
                _ => TokenKind::Eq,
            },
            b'!' => self.two_char(next, b'=', TokenKind::BangEq, TokenKind::Bang),
            b'<' => self.angle_kind(false),
            b'>' => self.angle_kind(true),
            b'+' => self.two_char(next, b'=', TokenKind::PlusEq, TokenKind::Plus),
            b'-' => self.minus_kind(next),
            b'*' => self.two_char(next, b'=', TokenKind::StarEq, TokenKind::Star),
            b'/' => self.two_char(next, b'=', TokenKind::SlashEq, TokenKind::Slash),
            b'%' => self.two_char(next, b'=', TokenKind::PercentEq, TokenKind::Percent),
            b'^' => self.two_char(next, b'=', TokenKind::CaretEq, TokenKind::Caret),
            b'&' => self.ampersand_kind(next),
            b'|' => self.pipe_kind(next),
            b'~' => match next {
                Some(b'>') => {
                    self.bump();
                    TokenKind::TildeArrow
                }
                _ => TokenKind::Tilde,
            },
            b'#' => TokenKind::Hash,
            b'@' => TokenKind::At,
            b'?' => TokenKind::Question,
            b'\n' | b'\r' => TokenKind::Newline,
            _ => TokenKind::ErrorToken,
        }
    }

    fn two_char(
        &mut self,
        next: Option<u8>,
        expected: u8,
        matched: TokenKind,
        single: TokenKind,
    ) -> TokenKind {
        if next == Some(expected) {
            self.bump();
            matched
        } else {
            single
        }
    }

    fn dot_kind(&mut self) -> TokenKind {
        if self.peek() != Some(b'.') {
            if self.is_digit() {
                while self.is_digit() {
                    self.bump();
                }
                return TokenKind::FloatLiteral;
            }
            return TokenKind::Dot;
        }
        self.bump();
        match self.peek() {
            Some(b'.') => {
                self.bump();
                TokenKind::DotDotDot
            }
            Some(b'=') => {
                self.bump();
                TokenKind::DotDotEq
            }
            _ => TokenKind::DotDot,
        }
    }

    fn angle_kind(&mut self, right: bool) -> TokenKind {
        let shift = if right { b'>' } else { b'<' };
        let shift_eq = if right {
            TokenKind::ShrEq
        } else {
            TokenKind::ShlEq
        };
        let shift_kind = if right {
            TokenKind::Shr
        } else {
            TokenKind::Shl
        };
        let less_eq = if right {
            TokenKind::GreaterEq
        } else {
            TokenKind::LessEq
        };
        let base = if right {
            TokenKind::Greater
        } else {
            TokenKind::Less
        };
        match self.peek() {
            Some(b'=') => {
                self.bump();
                less_eq
            }
            Some(next) if next == shift => {
                self.bump();
                if self.peek() == Some(b'=') {
                    self.bump();
                    shift_eq
                } else {
                    shift_kind
                }
            }
            _ => base,
        }
    }

    fn minus_kind(&mut self, next: Option<u8>) -> TokenKind {
        match next {
            Some(b'=') => {
                self.bump();
                TokenKind::MinusEq
            }
            Some(b'>') => {
                self.bump();
                TokenKind::Arrow
            }
            _ => TokenKind::Minus,
        }
    }

    fn ampersand_kind(&mut self, next: Option<u8>) -> TokenKind {
        match next {
            Some(b'=') => {
                self.bump();
                TokenKind::AmpEq
            }
            Some(b'&') => {
                self.bump();
                TokenKind::AmpAmp
            }
            _ => TokenKind::Amp,
        }
    }

    fn pipe_kind(&mut self, next: Option<u8>) -> TokenKind {
        match next {
            Some(b'=') => {
                self.bump();
                TokenKind::PipeEq
            }
            Some(b'|') => {
                self.bump();
                TokenKind::PipePipe
            }
            _ => TokenKind::Pipe,
        }
    }
}
