use super::{ParseResult, Parser};
use bpc_lexer::{Token, TokenKind};

pub(super) enum ItemHint {
    None,
    FinalState,
    View,
}

pub(super) struct ItemPrefix {
    pub(super) attributes: Vec<crate::ast::Attribute>,
    pub(super) exported: bool,
    pub(super) public: bool,
    pub(super) async_token: Option<Token>,
    pub(super) comptime_token: Option<Token>,
    pub(super) hint: ItemHint,
}

impl Parser {
    pub(super) fn parse_item_prefix(&mut self) -> ParseResult<ItemPrefix> {
        let mut attributes = self.parse_attributes()?;
        let public = self.eat(TokenKind::KwPub).is_some();
        let exported = self.eat(TokenKind::KwExport).is_some();
        let async_token = if self.at(TokenKind::KwAsync) && self.kind_at(1) == TokenKind::KwFn {
            Some(self.advance())
        } else {
            None
        };
        let comptime_token = if self.at(TokenKind::KwComptime) && self.kind_at(1) == TokenKind::KwFn
        {
            Some(self.advance())
        } else {
            None
        };
        if self.at(TokenKind::Identifier)
            && self.text(self.peek()) == "pure"
            && self.kind_at(1) == TokenKind::KwFn
        {
            let token = self.advance();
            attributes.push(crate::ast::Attribute {
                name: "pure".to_owned(),
                arg: None,
                span: token.span(),
            });
        }
        let final_state = self.at(TokenKind::Identifier)
            && self.text(self.peek()) == "final"
            && self.kind_at(1) == TokenKind::KwState;
        let is_view = self.at(TokenKind::Identifier)
            && self.text(self.peek()) == "view"
            && self.kind_at(1) == TokenKind::KwStruct;
        let hint = if final_state || is_view {
            self.advance();
            if final_state {
                ItemHint::FinalState
            } else {
                ItemHint::View
            }
        } else {
            ItemHint::None
        };
        if !attributes.is_empty()
            && !matches!(
                self.kind(),
                TokenKind::KwStruct
                    | TokenKind::KwEnum
                    | TokenKind::KwFn
                    | TokenKind::KwTrait
                    | TokenKind::KwImpl
                    | TokenKind::KwAsync
                    | TokenKind::KwComptime
            )
            && !self.at_leading_trait()
        {
            let span = attributes
                .first()
                .map_or_else(|| self.peek().span(), |attribute| attribute.span);
            self.error(
                span,
                "attributes are only supported on structs, enums and fields".to_owned(),
                "move the attribute to a struct, enum or struct field",
            );
            return Err(());
        }
        Ok(ItemPrefix {
            attributes,
            exported,
            public,
            async_token,
            comptime_token,
            hint,
        })
    }
}
