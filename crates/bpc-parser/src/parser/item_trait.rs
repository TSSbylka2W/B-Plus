use super::{ParseResult, Parser};
use crate::ast::{
    AssocTypeBinding, AssocTypeDecl, Attribute, ImplItem, Param, TraitItem, TraitMethod,
};
use bpc_lexer::TokenKind;

const TRAIT_WORDS: &[&str] = &[
    "pure",
    "total",
    "capability",
    "cap",
    "effect",
    "effectful",
    "impure",
];

impl Parser {
    pub(super) fn at_leading_trait(&self) -> bool {
        if self.kind() == TokenKind::KwTrait {
            return true;
        }
        let mut offset = 0_usize;
        while offset < 8 {
            match self.kind_at(offset) {
                TokenKind::KwTrait => return true,
                TokenKind::Identifier
                | TokenKind::LParen
                | TokenKind::RParen
                | TokenKind::Comma => offset += 1,
                _ => return false,
            }
        }
        false
    }

    pub(super) fn parse_trait(&mut self) -> ParseResult<TraitItem> {
        self.parse_trait_with(Vec::new())
    }

    pub(super) fn parse_leading_trait(
        &mut self,
        attributes: Vec<Attribute>,
    ) -> ParseResult<TraitItem> {
        self.parse_trait_with(attributes)
    }

    fn parse_trait_with(&mut self, mut constraints: Vec<Attribute>) -> ParseResult<TraitItem> {
        while self.kind() != TokenKind::KwTrait {
            constraints.push(self.parse_constraint_word()?);
        }
        self.expect(TokenKind::KwTrait, "expected trait")?;
        let (name, _) = self.expect_name("trait needs a name")?;
        let (type_params, _) = self.parse_type_params()?;
        while self.kind() != TokenKind::LBrace && self.at_constraint_word() {
            constraints.push(self.parse_constraint_word()?);
        }
        self.expect(TokenKind::LBrace, "expected { after trait name")?;
        let mut types = Vec::new();
        let mut methods = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated trait body")?;
            }
            if self.at(TokenKind::KwType) {
                types.push(self.parse_assoc_decl()?);
                continue;
            }
            self.parse_attributes()?;
            methods.push(self.parse_trait_method()?);
            let _ = self.eat(TokenKind::Semicolon);
        }
        self.expect(TokenKind::RBrace, "expected } after trait body")?;
        Ok(TraitItem {
            name,
            type_params,
            constraints,
            types,
            methods,
        })
    }

    fn parse_assoc_decl(&mut self) -> ParseResult<AssocTypeDecl> {
        let start = self.peek().start();
        self.expect(TokenKind::KwType, "expected type")?;
        let (name, _) = self.expect_name("associated type needs a name")?;
        if self.eat(TokenKind::Colon).is_some() {
            while !matches!(self.kind(), TokenKind::Semicolon | TokenKind::RBrace) {
                self.advance();
            }
        }
        let _ = self.eat(TokenKind::Semicolon);
        Ok(AssocTypeDecl {
            name,
            span: self.span(start),
        })
    }

    fn parse_assoc_binding(&mut self) -> ParseResult<AssocTypeBinding> {
        let start = self.peek().start();
        self.expect(TokenKind::KwType, "expected type")?;
        let (name, _) = self.expect_name("associated type needs a name")?;
        self.expect(TokenKind::Eq, "expected = in associated type binding")?;
        let ty = self.parse_type()?;
        let _ = self.eat(TokenKind::Semicolon);
        Ok(AssocTypeBinding {
            name,
            ty,
            span: self.span(start),
        })
    }

    fn at_constraint_word(&self) -> bool {
        self.at(TokenKind::Identifier) && TRAIT_WORDS.contains(&self.text(self.peek()))
    }

    fn parse_constraint_word(&mut self) -> ParseResult<Attribute> {
        let token = self.peek();
        if token.kind() != TokenKind::Identifier || !TRAIT_WORDS.contains(&self.text(token)) {
            self.error_at(
                token,
                format!("expected trait constraint, found {}", token.kind().name()),
                "use pure, total or capability before trait",
            );
            return Err(());
        }
        let start = token.start();
        let raw = self.text(token).to_owned();
        self.advance();
        let name = match raw.as_str() {
            "cap" | "effect" | "effectful" | "impure" => "capability".to_owned(),
            _ => raw,
        };
        let mut arg = None;
        let mut arg_values = Vec::new();
        if matches!(self.kind(), TokenKind::LParen) {
            self.advance();
            while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                let (value, _) =
                    self.expect_name("capability constraint needs a capability name")?;
                arg_values.push(value);
                if self.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "expected ) after capability constraint")?;
        }
        if !arg_values.is_empty() {
            arg = Some(arg_values.join(","));
        }
        Ok(Attribute {
            name,
            arg,
            span: self.span(start),
        })
    }

    fn parse_trait_method(&mut self) -> ParseResult<TraitMethod> {
        let start = self.peek().start();
        self.expect(TokenKind::KwFn, "expected fn in trait body")?;
        let (name, _) = self.expect_name("trait method needs a name")?;
        let _ = self.parse_type_params()?;
        let params = self.parse_signature_params()?;
        let return_type = if self.eat(TokenKind::Arrow).is_some() {
            self.parse_type()?
        } else {
            crate::ast::TypeExpr::Named("void".to_owned())
        };
        if self.at(TokenKind::LBrace) {
            let _ = self.parse_block()?;
        } else {
            let _ = self.eat(TokenKind::Semicolon);
        }
        Ok(TraitMethod {
            name,
            params,
            return_type,
            span: self.span(start),
        })
    }

    fn parse_signature_params(&mut self) -> ParseResult<Vec<Param>> {
        self.expect(TokenKind::LParen, "expected ( after function name")?;
        let mut params = Vec::new();
        while !self.at(TokenKind::RParen) {
            let (name, _) = self.expect_name("parameter needs a name")?;
            self.expect(TokenKind::Colon, "expected : after parameter name")?;
            let ty = self.parse_type()?;
            params.push(Param { name, ty });
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect(TokenKind::RParen, "expected ) after parameters")?;
        Ok(params)
    }

    pub(super) fn parse_impl(&mut self) -> ParseResult<ImplItem> {
        self.expect(TokenKind::KwImpl, "expected impl")?;
        let (type_params, _const_params, bounds) = if self.at(TokenKind::Less) {
            self.parse_bounded_type_params()?
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        let (first, _) = self.expect_name("impl needs a trait or type name")?;
        let (trait_name, type_name) = if self.eat(TokenKind::KwFor).is_some() {
            let ty = self.parse_type()?;
            (first, ty.render())
        } else if self.eat(TokenKind::Colon).is_some() {
            let (trait_name, _) = self.expect_name("impl needs a trait name")?;
            (trait_name, first)
        } else {
            self.error(
                self.peek().span(),
                "expected `for` or `:` in impl header".to_owned(),
                "write `impl Trait for Type { ... }`",
            );
            return Err(());
        };
        self.expect(TokenKind::LBrace, "expected { after impl header")?;
        let mut types = Vec::new();
        let mut methods = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated impl body")?;
            }
            if self.at(TokenKind::KwType) {
                types.push(self.parse_assoc_binding()?);
                continue;
            }
            let attributes = self.parse_attributes()?;
            let mut method = self.parse_function()?;
            method.attributes = attributes;
            methods.push(method);
        }
        self.expect(TokenKind::RBrace, "expected } after impl body")?;
        Ok(ImplItem {
            trait_name,
            type_name,
            type_params,
            bounds,
            types,
            methods,
        })
    }
}
