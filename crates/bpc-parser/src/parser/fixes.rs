use bpc_diagnostics::{ByteSpan, Edit, Fix, FixSafety};
use bpc_lexer::TokenKind;

pub(super) fn missing_delimiter_fix(kind: TokenKind, span: ByteSpan) -> Option<Fix> {
    if !matches!(
        kind,
        TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace
    ) {
        return None;
    }
    let symbol = kind.name();
    let edit = Edit::try_new(span.start(), span.start(), symbol).ok()?;
    let title = format!("insert missing `{symbol}`");
    Fix::try_new(title, FixSafety::Safe, vec![edit]).ok()
}
