use super::neuro::{int_type_bounds, parse_signed_int};
use super::{ParseResult, Parser};
use crate::ast::{Attribute, Item, ItemKind};
use bpc_lexer::TokenKind;

impl Parser {
    pub fn parse_oscillator(&mut self) -> ParseResult<Item> {
        self.expect(TokenKind::Identifier, "expected oscillator")?;
        let (name, span) = self.expect_name("oscillator needs a name")?;
        self.expect(TokenKind::Colon, "expected : after oscillator name")?;
        let ty = self.parse_type()?;
        let Some((base, _, _)) = int_type_bounds(&ty) else {
            self.error(
                span,
                "oscillator needs an integer type".to_owned(),
                "use `u8`",
            );
            return Err(());
        };
        self.expect_ident_word("period")?;
        let period = parse_signed_int(self)?.max(1);
        if self.at(TokenKind::Identifier) && matches!(self.text(self.peek()), "ms" | "us" | "tick")
        {
            self.advance();
        }
        let phase = if self.at_ident_word("phase") {
            self.advance();
            parse_signed_int(self)?
        } else {
            0
        };
        let sync = self.neuro_sym(&format!("osc_{name}"));
        let source = format!(
            "var {name}: {base} = 0\n\
             #[neuro]\n\
             fn {sync}() {{\n\
                 let period: i64 = {period}\n\
                 if period > 0 {{\n\
                     let value: i64 = ((monotonic_ms() + {phase}) / period) % 256\n\
                     {name} = value as {base}\n\
                 }}\n\
             }}\n"
        );
        let mut items = self.inject_neuro_source(&source)?;
        if let Some(Item {
            kind: ItemKind::Function(function),
            ..
        }) = items.get_mut(1)
        {
            function.attributes.push(Attribute {
                name: "neuro_oscillator".to_owned(),
                arg: Some(format!("{name}|{period}|{phase}")),
                span,
            });
        }
        let first = items.remove(0);
        self.neuro_osc.push((name, sync));
        self.pending_functions.extend(items);
        Ok(first)
    }

    pub fn parse_modulator(&mut self) -> ParseResult<Item> {
        self.expect(TokenKind::Identifier, "expected modulator")?;
        let (name, _) = self.expect_name("modulator needs a name")?;
        self.expect(TokenKind::Colon, "expected : after modulator name")?;
        let ty = self.parse_type()?;
        let Some((base, _, _)) = int_type_bounds(&ty) else {
            self.error(
                self.peek().span(),
                "modulator needs an integer type".to_owned(),
                "use `u8`",
            );
            return Err(());
        };
        if self.at_ident_word("value") || self.at_ident_word("default") {
            self.advance();
        }
        let init = if self.eat(TokenKind::Eq).is_some() {
            let expr = self.with_struct_literal(false, Self::parse_expr)?;
            let start = expr.span.start() as usize;
            let end = expr.span.end() as usize;
            self.source.get(start..end).unwrap_or("255").to_owned()
        } else {
            "255".to_owned()
        };
        let source = format!("var {name}: {base} = {init}\n");
        let mut items = self.inject_neuro_source(&source)?;
        let first = items.remove(0);
        self.pending_functions.extend(items);
        Ok(first)
    }
}
