use bpc_diagnostics::Diagnostic;
use bpc_lexer::{Lexer, Token, TokenKind};

pub fn format_source(source: &str, file: &str) -> Result<String, Vec<Diagnostic>> {
    bpc_parser::parse_program(source, file).map_err(|error| error.into_diagnostics())?;
    let tokens: Vec<Token> = Lexer::new(source, 0)
        .lex()
        .into_iter()
        .filter(|token| token.kind() != TokenKind::Eof)
        .collect();
    let mut writer = Writer::new(source);
    let mut for_header = false;
    for (index, token) in tokens.iter().copied().enumerate() {
        let kind = token.kind();
        if kind == TokenKind::Newline {
            writer.newline();
            continue;
        }
        if kind == TokenKind::KwFor {
            for_header = true;
        }
        match kind {
            TokenKind::LBrace => {
                writer.write_token(token, true);
                let empty = next_significant(&tokens, index + 1) == Some(TokenKind::RBrace);
                if empty {
                    writer.prev = Some(TokenKind::LBrace);
                } else {
                    writer.newline();
                    writer.indent += 1;
                }
                for_header = false;
            }
            TokenKind::RBrace => {
                if writer.prev != Some(TokenKind::LBrace) {
                    writer.indent = writer.indent.saturating_sub(1);
                    writer.newline();
                }
                writer.write_token(token, false);
                let next = next_significant(&tokens, index + 1);
                if !next.is_some_and(continues_after_brace) {
                    writer.newline();
                }
            }
            TokenKind::Semicolon => {
                writer.write_token(token, false);
                if !for_header {
                    writer.newline();
                }
            }
            TokenKind::LineComment => {
                writer.write_token(token, true);
                writer.newline();
            }
            TokenKind::BlockComment | TokenKind::DocCommentSingle | TokenKind::DocCommentMulti => {
                writer.write_token(token, true);
                if token.text(source).contains('\n') {
                    writer.newline();
                }
            }
            _ => writer.write_token(token, true),
        }
    }
    if !writer.out.is_empty() && !writer.out.ends_with('\n') {
        writer.out.push('\n');
    }
    Ok(writer.out)
}

fn next_significant(tokens: &[Token], start: usize) -> Option<TokenKind> {
    tokens
        .get(start..)?
        .iter()
        .map(|token| token.kind())
        .find(|kind| *kind != TokenKind::Newline)
}

fn continues_after_brace(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Semicolon
            | TokenKind::Comma
            | TokenKind::RParen
            | TokenKind::RBracket
            | TokenKind::Dot
            | TokenKind::DotDot
            | TokenKind::DotDotEq
            | TokenKind::Colon
            | TokenKind::ColonColon
            | TokenKind::KwElse
            | TokenKind::Question
            | TokenKind::TildeArrow
    )
}

fn is_type_word(kind: TokenKind) -> bool {
    kind == TokenKind::Identifier
        || matches!(
            kind,
            TokenKind::KwVoid
                | TokenKind::KwBool
                | TokenKind::KwI8
                | TokenKind::KwI16
                | TokenKind::KwI32
                | TokenKind::KwI64
                | TokenKind::KwU8
                | TokenKind::KwU16
                | TokenKind::KwU32
                | TokenKind::KwU64
                | TokenKind::KwF32
                | TokenKind::KwF64
                | TokenKind::KwString
                | TokenKind::KwAny
        )
}

fn is_word_like(kind: TokenKind) -> bool {
    kind == TokenKind::Identifier || kind.is_keyword() || kind.is_literal()
}

fn needs_space(prev: TokenKind, next: TokenKind) -> bool {
    if matches!(
        next,
        TokenKind::RParen
            | TokenKind::RBracket
            | TokenKind::Comma
            | TokenKind::Semicolon
            | TokenKind::Dot
            | TokenKind::DotDot
            | TokenKind::DotDotEq
            | TokenKind::Colon
            | TokenKind::ColonColon
            | TokenKind::Question
    ) {
        return false;
    }
    if matches!(
        prev,
        TokenKind::LParen
            | TokenKind::LBracket
            | TokenKind::Dot
            | TokenKind::DotDot
            | TokenKind::DotDotEq
            | TokenKind::ColonColon
            | TokenKind::Question
            | TokenKind::At
            | TokenKind::Hash
            | TokenKind::Dollar
            | TokenKind::Tilde
    ) {
        return false;
    }
    if next == TokenKind::LParen {
        return !(is_word_like(prev) || matches!(prev, TokenKind::RParen | TokenKind::RBracket));
    }
    if next == TokenKind::LBracket {
        return !(is_word_like(prev) || matches!(prev, TokenKind::RParen | TokenKind::RBracket));
    }
    if prev == TokenKind::RBracket && is_type_word(next) {
        return false;
    }
    if next == TokenKind::LBrace {
        return !matches!(prev, TokenKind::LParen | TokenKind::LBracket);
    }
    true
}

struct Writer<'a> {
    source: &'a str,
    out: String,
    indent: usize,
    at_line_start: bool,
    prev: Option<TokenKind>,
}

impl<'a> Writer<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            out: String::new(),
            indent: 0,
            at_line_start: true,
            prev: None,
        }
    }

    fn write_token(&mut self, token: Token, allow_space: bool) {
        if self.at_line_start {
            for _ in 0..self.indent {
                self.out.push_str("    ");
            }
            self.at_line_start = false;
        } else if allow_space
            && self
                .prev
                .is_some_and(|prev| needs_space(prev, token.kind()))
        {
            self.out.push(' ');
        }
        self.out.push_str(token.text(self.source));
        self.prev = Some(token.kind());
    }

    fn newline(&mut self) {
        if !self.at_line_start {
            self.out.push('\n');
            self.at_line_start = true;
            self.prev = None;
        }
    }
}
