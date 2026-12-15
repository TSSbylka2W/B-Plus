use crate::token_kind::TokenKind;
use bpc_diagnostics::ByteSpan;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Token {
    kind: TokenKind,
    span: ByteSpan,
}

impl Token {
    #[must_use]
    pub const fn new(kind: TokenKind, start: u32, end: u32) -> Self {
        let span = ByteSpan::saturating_new(start, end);
        Self { kind, span }
    }

    #[must_use]
    pub const fn kind(self) -> TokenKind {
        self.kind
    }

    #[must_use]
    pub const fn span(self) -> ByteSpan {
        self.span
    }

    #[must_use]
    pub const fn start(self) -> u32 {
        self.span.start()
    }

    #[must_use]
    pub const fn end(self) -> u32 {
        self.span.end()
    }

    #[must_use]
    pub fn text(self, source: &str) -> &str {
        let start = usize::try_from(self.span.start()).unwrap_or(usize::MAX);
        let end = usize::try_from(self.span.end()).unwrap_or(start);
        source.get(start..end).unwrap_or("")
    }
}
