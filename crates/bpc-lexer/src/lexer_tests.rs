use crate::lexer::Lexer;
use crate::token_kind::TokenKind;

fn kinds(source: &str) -> Vec<TokenKind> {
    Lexer::new(source, 0)
        .lex()
        .into_iter()
        .map(|token| token.kind())
        .filter(|kind| *kind != TokenKind::Newline)
        .collect()
}

#[test]
fn lexes_function_with_keywords_and_punctuation() {
    let source = "fn main() { let x = 42; }";
    assert_eq!(
        kinds(source),
        vec![
            TokenKind::KwFn,
            TokenKind::Identifier,
            TokenKind::LParen,
            TokenKind::RParen,
            TokenKind::LBrace,
            TokenKind::KwLet,
            TokenKind::Identifier,
            TokenKind::Eq,
            TokenKind::IntLiteral,
            TokenKind::Semicolon,
            TokenKind::RBrace,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_cyrillic_keywords() {
    let source = "фн main() { если истина { вернуть; } }";
    assert_eq!(
        kinds(source),
        vec![
            TokenKind::KwFn,
            TokenKind::Identifier,
            TokenKind::LParen,
            TokenKind::RParen,
            TokenKind::LBrace,
            TokenKind::KwIf,
            TokenKind::KwTrue,
            TokenKind::LBrace,
            TokenKind::KwReturn,
            TokenKind::Semicolon,
            TokenKind::RBrace,
            TokenKind::RBrace,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexes_operators_and_ranges() {
    let source = "a <<= 2; b >>= 1; c == d != e <= f >= g; 1..=9; x...; match x { _ => 1 }";
    let kinds = kinds(source);
    for expected in [
        TokenKind::ShlEq,
        TokenKind::ShrEq,
        TokenKind::EqEq,
        TokenKind::BangEq,
        TokenKind::LessEq,
        TokenKind::GreaterEq,
        TokenKind::DotDotEq,
        TokenKind::DotDotDot,
        TokenKind::FatArrow,
    ] {
        assert!(kinds.contains(&expected), "missing {expected:?}");
    }
}

#[test]
fn lexes_pipeline_arrow_apart_from_tilde() {
    assert_eq!(
        kinds("~x ~> f"),
        vec![
            TokenKind::Tilde,
            TokenKind::Identifier,
            TokenKind::TildeArrow,
            TokenKind::Identifier,
            TokenKind::Eof,
        ]
    );
    assert_eq!(TokenKind::TildeArrow.name(), "~>");
    assert_eq!(TokenKind::TildeArrow.spelling(), "~>");
    assert!(TokenKind::TildeArrow.is_operator());
}

#[test]
fn lexes_literals_and_comments() {
    let source = "0xFF 0b1010 0o77 1_000 3.14 1e10 2.5f64 \"hi\\n\" 'a' b'x' b\"bytes\" // line\n-- dash\n/* block /* nested */ */ @/ doc\n@* doc */ \"\"\"multi\"\"\"";
    let kinds = kinds(source);
    for expected in [
        TokenKind::IntLiteral,
        TokenKind::FloatLiteral,
        TokenKind::StringLiteral,
        TokenKind::CharLiteral,
        TokenKind::ByteLiteral,
        TokenKind::ByteStringLiteral,
        TokenKind::LineComment,
        TokenKind::BlockComment,
        TokenKind::DocCommentSingle,
        TokenKind::DocCommentMulti,
    ] {
        assert!(kinds.contains(&expected), "missing {expected:?}");
    }
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == TokenKind::IntLiteral)
            .count(),
        4
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == TokenKind::LineComment)
            .count(),
        2
    );
    assert!(kinds.contains(&TokenKind::StringLiteral));
    assert!(kinds.contains(&TokenKind::DocCommentMulti));
}

#[test]
fn lexes_empty_string_literal() {
    assert_eq!(
        kinds("let s = \"\";"),
        vec![
            TokenKind::KwLet,
            TokenKind::Identifier,
            TokenKind::Eq,
            TokenKind::StringLiteral,
            TokenKind::Semicolon,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn spans_point_into_source() {
    let source = "let value = 10;";
    let tokens = Lexer::new(source, 5).lex();
    assert_eq!(tokens[0].text(source), "let");
    assert_eq!(tokens[1].text(source), "value");
    assert_eq!(tokens[3].text(source), "10");
    let last = *tokens.last().expect("eof token");
    assert_eq!(last.kind(), TokenKind::Eof);
    assert_eq!(last.start(), 15);
    assert_eq!(last.end(), 15);
}

#[test]
fn unterminated_string_reports_error_token() {
    let kinds = kinds("\"unterminated");
    assert!(kinds.contains(&TokenKind::ErrorToken));
}

#[test]
fn lexes_every_example_without_panicking() {
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let Ok(entries) = std::fs::read_dir(examples) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.path().extension().and_then(std::ffi::OsStr::to_str) != Some("bplus") {
            continue;
        }
        let Ok(summary) = entry.metadata() else {
            continue;
        };
        if !summary.is_file() {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let tokens = Lexer::new(&source, 0).lex();
        assert_ne!(tokens.len(), 0);
    }
}
