use bpc_lexer::TokenKind;

const NAME_KEYWORDS: &[TokenKind] = &[
    TokenKind::KwPrint,
    TokenKind::KwRun,
    TokenKind::KwFree,
    TokenKind::KwBody,
    TokenKind::KwStep,
    TokenKind::KwPublish,
    TokenKind::KwEnter,
    TokenKind::KwExit,
    TokenKind::KwPanic,
    TokenKind::KwSizeof,
    TokenKind::KwAlignof,
    TokenKind::KwTypeof,
    TokenKind::KwThis,
    TokenKind::KwSuper,
    TokenKind::KwMachine,
    TokenKind::KwKernel,
    TokenKind::KwType,
];

pub(super) fn is_name_keyword(kind: TokenKind) -> bool {
    NAME_KEYWORDS.contains(&kind)
}

pub(super) fn can_start_expr(kind: TokenKind) -> bool {
    is_name_keyword(kind)
        || matches!(
            kind,
            TokenKind::IntLiteral
                | TokenKind::FloatLiteral
                | TokenKind::StringLiteral
                | TokenKind::CharLiteral
                | TokenKind::ByteLiteral
                | TokenKind::ByteStringLiteral
                | TokenKind::KwTrue
                | TokenKind::KwFalse
                | TokenKind::KwNull
                | TokenKind::Identifier
                | TokenKind::KwSelf
                | TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::KwIf
                | TokenKind::KwMatch
                | TokenKind::KwWhen
                | TokenKind::KwReturn
                | TokenKind::KwBreak
                | TokenKind::KwContinue
                | TokenKind::Minus
                | TokenKind::Bang
                | TokenKind::Tilde
                | TokenKind::Amp
                | TokenKind::Star
                | TokenKind::KwNot
                | TokenKind::KwRef
                | TokenKind::KwDeref
                | TokenKind::KwTry
                | TokenKind::KwAwait
        )
}
