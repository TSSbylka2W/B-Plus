use super::{ParseResult, Parser};
use crate::ast::{ConstExpr, TraitBound, TypeExpr};
use bpc_lexer::TokenKind;

const TYPE_KEYWORDS: &[TokenKind] = &[
    TokenKind::KwI8,
    TokenKind::KwI16,
    TokenKind::KwI32,
    TokenKind::KwI64,
    TokenKind::KwU8,
    TokenKind::KwU16,
    TokenKind::KwU32,
    TokenKind::KwU64,
    TokenKind::KwF32,
    TokenKind::KwF64,
    TokenKind::KwBool,
    TokenKind::KwString,
    TokenKind::KwVoid,
    TokenKind::KwAny,
];
mod ty_part1;
