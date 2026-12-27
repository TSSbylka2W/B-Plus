use super::{ParseResult, Parser};
use crate::ast::{Attribute, ContractClause, ContractKind};
use bpc_lexer::TokenKind;

const EFFECT_NAMES: [&str; 7] = ["Net", "NetRaw", "NetLocal", "Fs", "Global", "Ffi", "Proc"];

impl Parser {
    pub(crate) fn parse_function_clauses(
        &mut self,
    ) -> ParseResult<(Vec<ContractClause>, Vec<Attribute>)> {
        let mut clauses = Vec::new();
        let mut needs = Vec::new();
        loop {
            if !self.at(TokenKind::Identifier) {
                break;
            }
            let keyword = self.text(self.peek()).to_owned();
            if keyword == "needs" {
                let start = self.advance().start();
                let names = self.parse_effect_names(start, "needs")?;
                needs.push(Attribute {
                    name: "needs".to_owned(),
                    arg: Some(names.join(",")),
                    span: self.span(start),
                });
                let _ = self.eat(TokenKind::Comma);
                continue;
            }
            let kind = match keyword.as_str() {
                "requires" => ContractKind::Requires,
                "ensures" => ContractKind::Ensures,
                "decreases" => ContractKind::Decreases,
                _ => break,
            };
            let start = self.advance().start();
            let expr = self.with_struct_literal(false, Self::parse_expr)?;
            clauses.push(ContractClause {
                kind,
                expr,
                span: self.span(start),
            });
            let _ = self.eat(TokenKind::Comma);
        }
        Ok((clauses, needs))
    }

    pub(crate) fn parse_effect_names(
        &mut self,
        start: u32,
        keyword: &str,
    ) -> ParseResult<Vec<String>> {
        let mut names: Vec<String> = Vec::new();
        let braced = self.eat(TokenKind::LBrace).is_some();
        loop {
            if braced && self.at(TokenKind::RBrace) {
                break;
            }
            let help = format!("expected capability name after `{keyword}`");
            let (name, name_span) = self.expect_name(&help)?;
            if !EFFECT_NAMES.contains(&name.as_str()) {
                self.error_code(
                    "E0001",
                    name_span,
                    format!("unknown effect `{name}` in `{keyword}`"),
                    "use a capability type: Fs, Net, NetRaw, NetLocal, Global, Ffi or Proc",
                );
                return Err(());
            }
            if !names.contains(&name) {
                names.push(name);
            }
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        if braced {
            self.expect(TokenKind::RBrace, "expected } after effect list")?;
        }
        if names.is_empty() {
            self.error_code(
                "E0001",
                self.span(start),
                format!("`{keyword}` requires at least one capability"),
                "add Fs, Net, NetRaw, NetLocal, Global, Ffi or Proc",
            );
            return Err(());
        }
        Ok(names)
    }

    pub(crate) fn parse_provider_names(
        &mut self,
        start: u32,
        keyword: &str,
    ) -> ParseResult<Vec<String>> {
        let mut names: Vec<String> = Vec::new();
        let braced = self.eat(TokenKind::LBrace).is_some();
        loop {
            if braced && self.at(TokenKind::RBrace) {
                break;
            }
            let help = format!("expected provider name after `{keyword}`");
            let (first, first_span) = self.expect_name(&help)?;
            let mut raw = first;
            if self.eat(TokenKind::Dot).is_some() {
                let member_help = format!("expected provider member after `{raw}.`");
                let (member, _) = self.expect_name(&member_help)?;
                raw.push('.');
                raw.push_str(&member);
            }
            if self.eat(TokenKind::LParen).is_some() {
                let token = self.expect(
                    TokenKind::IntLiteral,
                    "expected integer provider argument",
                )?;
                let digits = self.text(token).replace('_', "");
                raw.push('(');
                raw.push_str(&digits);
                raw.push(')');
                self.expect(TokenKind::RParen, "expected ) after provider argument")?;
            }
            if !bpc_services::ProviderCatalog::is_known(&raw) {
                self.error_code(
                    "E0001",
                    self.span(first_span.start()),
                    format!("unknown provider `{raw}` in `{keyword}`"),
                    &bpc_services::ProviderCatalog::help(),
                );
                return Err(());
            }
            if !names.contains(&raw) {
                names.push(raw);
            }
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        if braced {
            self.expect(TokenKind::RBrace, "expected } after provider list")?;
        }
        if names.is_empty() {
            self.error_code(
                "E0001",
                self.span(start),
                format!("`{keyword}` requires at least one provider"),
                &bpc_services::ProviderCatalog::help(),
            );
            return Err(());
        }
        Ok(names)
    }
}
