#![allow(clippy::match_same_arms)]

use crate::token_kind::TokenKind;

impl TokenKind {
    #[must_use]
    pub const fn code(self) -> u16 {
        self as u16
    }

    #[must_use]
    pub const fn is_keyword(self) -> bool {
        let code = self.code();
        code >= Self::KwFn.code() && code <= Self::KwCxx.code()
    }

    #[must_use]
    pub const fn is_literal(self) -> bool {
        let code = self.code();
        code >= Self::IntLiteral.code() && code <= Self::NullLiteral.code()
    }

    #[must_use]
    pub const fn is_operator(self) -> bool {
        let code = self.code();
        code >= Self::Plus.code() && code <= Self::PlusPlus.code()
    }

    #[must_use]
    pub const fn is_delimiter(self) -> bool {
        let code = self.code();
        code >= Self::LParen.code() && code <= Self::ExclMark.code()
    }

    #[must_use]
    pub const fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::Whitespace
                | Self::Newline
                | Self::Tab
                | Self::LineComment
                | Self::BlockComment
                | Self::DocCommentSingle
                | Self::DocCommentMulti
        )
    }

    #[must_use]
    pub const fn is_open_delimiter(self) -> bool {
        matches!(
            self,
            Self::LParen | Self::LBrace | Self::LBracket | Self::LAngle
        )
    }

    #[must_use]
    pub const fn is_close_delimiter(self) -> bool {
        matches!(
            self,
            Self::RParen | Self::RBrace | Self::RBracket | Self::RAngle
        )
    }

    #[must_use]
    pub const fn matching_close(self) -> Option<Self> {
        match self {
            Self::LParen => Some(Self::RParen),
            Self::LBrace => Some(Self::RBrace),
            Self::LBracket => Some(Self::RBracket),
            Self::LAngle => Some(Self::RAngle),
            _ => None,
        }
    }

    #[must_use]
    pub const fn spelling(self) -> &'static str {
        self.name()
    }
}

#[cfg(test)]
mod tests {
    use super::TokenKind;

    #[test]
    fn classifies_kinds() {
        assert!(TokenKind::KwFn.is_keyword());
        assert!(!TokenKind::Identifier.is_keyword());
        assert!(TokenKind::IntLiteral.is_literal());
        assert!(TokenKind::Plus.is_operator());
        assert!(TokenKind::PipePipe.is_operator());
        assert!(!TokenKind::Newline.is_operator());
        assert!(TokenKind::Semicolon.is_delimiter());
        assert!(TokenKind::Newline.is_trivia());
        assert!(TokenKind::LParen.is_open_delimiter());
        assert_eq!(TokenKind::LBrace.matching_close(), Some(TokenKind::RBrace));
        assert_eq!(TokenKind::Comma.matching_close(), None);
    }
}
