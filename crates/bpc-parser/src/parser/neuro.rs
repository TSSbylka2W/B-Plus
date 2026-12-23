use super::{ParseResult, Parser};
use crate::ast::{Attribute, Item, ItemKind, RangeBound, TypeExpr};
use bpc_lexer::TokenKind;

#[derive(Clone, Debug)]
pub struct LeakyInfo {
    pub name: String,
    pub integrate: String,
    pub ready: String,
    pub fire: String,
}

#[derive(Clone, Debug)]
pub struct PlasticParam {
    pub name: String,
    pub is_u4: bool,
}

fn plastic_is_u4(ty: &TypeExpr) -> bool {
    match ty {
        TypeExpr::Array { element, .. } => matches!(
            element.as_ref(),
            TypeExpr::Range { base, hi, .. }
                if base == "u8" && hi.as_const() == Some(16)
        ),
        _ => false,
    }
}

fn const_i128(bound: &RangeBound) -> Option<i128> {
    bound.as_const()
}

pub fn int_type_bounds(ty: &TypeExpr) -> Option<(String, i128, i128)> {
    match ty {
        TypeExpr::Range { base, lo, hi } => Some((base.clone(), const_i128(lo)?, const_i128(hi)?)),
        TypeExpr::Named(name) => {
            let (lo, hi) = crate::ast::int_bounds(name)?;
            Some((name.clone(), lo, hi.saturating_sub(1)))
        }
        _ => None,
    }
}

pub fn parse_signed_int(parser: &mut Parser) -> ParseResult<i128> {
    let negative = parser.eat(TokenKind::Minus).is_some();
    let token = parser.expect(TokenKind::IntLiteral, "expected integer literal")?;
    let text = parser.text(token);
    let digits = text
        .find(|ch: char| !ch.is_ascii_digit() && ch != '_')
        .map_or(text, |end| &text[..end]);
    let raw = digits.replace('_', "");
    let value = raw.parse::<i128>().map_err(|_| {
        parser.error(
            token.span(),
            "invalid integer literal".to_owned(),
            "use decimal digits",
        );
    })?;
    Ok(if negative { -value } else { value })
}

impl Parser {
    pub fn parse_leaky(&mut self) -> ParseResult<Item> {
        self.expect(TokenKind::Identifier, "expected leaky")?;
        let (name, name_span) = self.expect_name("leaky declaration needs a name")?;
        self.expect(TokenKind::Colon, "expected : after leaky name")?;
        let ty = self.parse_type()?;
        let Some((base, lo, hi)) = int_type_bounds(&ty) else {
            self.error(
                name_span,
                "leaky declaration needs an integer type".to_owned(),
                "write `leaky V: i16[0..100] decay -2/tick refractory 5ms`",
            );
            return Err(());
        };
        self.expect_ident_word("decay")?;
        let decay = parse_signed_int(self)?;
        self.expect(TokenKind::Slash, "expected /tick after decay value")?;
        self.expect_ident_word("tick")?;
        let refractory = if self.at_ident_word("refractory") {
            self.advance();
            let value = parse_signed_int(self)?;
            if self.at_ident_word("ms") {
                self.advance();
            }
            value.max(0)
        } else {
            0
        };
        let last = self.neuro_sym(&format!("last_{name}"));
        let adv = self.neuro_sym(&format!("advance_{name}"));
        let integrate = self.neuro_sym(&format!("integrate_{name}"));
        let ready = self.neuro_sym(&format!("ready_{name}"));
        let fire = self.neuro_sym(&format!("fire_{name}"));
        let global_ty = match &ty {
            TypeExpr::Range { .. } => format!("{base}[{lo}..{}]", hi.saturating_add(1)),
            _ => base.clone(),
        };
        let init = if lo <= 0 && 0 <= hi { 0 } else { lo };
        let source = format!(
            "var {name}: {global_ty} = {init}\n\
             var {last}: u32 = 0\n\
             #[neuro]\n\
             fn {adv}() {{\n\
                 var v: i64 = ({name} as i64) + ({decay})\n\
                 if v < {lo} {{ v = {lo} }}\n\
                 if v > {hi} {{ v = {hi} }}\n\
                 {name} = v as {base}\n\
             }}\n\
             #[neuro]\n\
             fn {integrate}(delta: i64) {{\n\
                 {adv}()\n\
                 var v: i64 = ({name} as i64) + delta\n\
                 if v < {lo} {{ v = {lo} }}\n\
                 if v > {hi} {{ v = {hi} }}\n\
                 {name} = v as {base}\n\
             }}\n\
             #[neuro]\n\
             fn {ready}() -> bool {{\n\
                 if {last} == 0 {{ return true }}\n\
                 let now: i64 = monotonic_ms()\n\
                 let prev: i64 = ({last} as i64) - 1\n\
                 if now - prev < {refractory} {{ return false }}\n\
                 return true\n\
             }}\n\
             #[neuro]\n\
             fn {fire}() {{\n\
                 {last} = (monotonic_ms() + 1) as u32\n\
                 {name} = {lo} as {base}\n\
             }}\n"
        );
        let mut items = self.inject_neuro_source(&source)?;
        let meta = Attribute {
            name: "neuro_leaky".to_owned(),
            arg: Some(format!("{name}|{base}|{lo}|{hi}|{decay}|{refractory}")),
            span: name_span,
        };
        if let Some(Item {
            kind: ItemKind::Function(function),
            ..
        }) = items.get_mut(2)
        {
            function.attributes.push(meta);
        }
        if items.is_empty() {
            self.error(
                name_span,
                "failed to generate leaky state".to_owned(),
                "check leaky declaration",
            );
            return Err(());
        }
        let first = items.remove(0);
        self.neuro_leaky.push(LeakyInfo {
            name,
            integrate,
            ready,
            fire,
        });
        self.pending_functions.extend(items);
        Ok(first)
    }

    pub fn parse_column(&mut self) -> ParseResult<Vec<Item>> {
        let start = self.peek().start();
        self.expect(TokenKind::Identifier, "expected column")?;
        let (name, _) = self.expect_name("column needs a name")?;
        if self.soa_start(true) {
            return self.parse_soa_declaration("column", &name, start);
        }
        self.expect(TokenKind::LBrace, "expected { after column name")?;
        let mut items = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated column body")?;
            }
            let mut item = self.parse_item()?;
            if let ItemKind::Function(function) = &mut item.kind {
                function.attributes.push(Attribute {
                    name: "neuro_column".to_owned(),
                    arg: Some(name.clone()),
                    span: self.span(start),
                });
            }
            items.push(item);
        }
        self.expect(TokenKind::RBrace, "expected } after column body")?;
        if items.is_empty() {
            self.error(
                self.span(start),
                "column needs at least one item".to_owned(),
                "add a soma or leaky declaration",
            );
            return Err(());
        }
        Ok(items)
    }

    pub fn plastic_param(&self, name: &str) -> Option<bool> {
        self.plastic_params
            .iter()
            .find(|param| param.name == name)
            .map(|param| param.is_u4)
    }

    pub fn collect_plastic_params(&mut self, params: &[crate::ast::Param]) -> Vec<PlasticParam> {
        let previous = std::mem::take(&mut self.plastic_params);
        for param in params {
            if let TypeExpr::Plastic(inner) = &param.ty {
                let is_u4 = plastic_is_u4(inner);
                self.plastic_params.push(PlasticParam {
                    name: param.name.clone(),
                    is_u4,
                });
            }
        }
        previous
    }

    pub fn leaky_integrate(&self, name: &str) -> Option<String> {
        self.neuro_leaky
            .iter()
            .find(|info| info.name == name)
            .map(|info| info.integrate.clone())
    }

    pub fn leaky_readies(&self) -> Vec<String> {
        self.neuro_leaky
            .iter()
            .map(|info| info.ready.clone())
            .collect()
    }

    pub fn leaky_fires(&self) -> Vec<String> {
        self.neuro_leaky
            .iter()
            .map(|info| info.fire.clone())
            .collect()
    }

    pub fn expect_ident_word(&mut self, word: &str) -> ParseResult<()> {
        if self.at_ident_word(word) {
            self.advance();
            return Ok(());
        }
        let span = self.peek().span();
        self.error(
            span,
            format!("expected `{word}`"),
            "check the declaration syntax",
        );
        Err(())
    }

    pub fn at_ident_word(&self, word: &str) -> bool {
        self.kind() == TokenKind::Identifier && self.text(self.peek()) == word
    }
}
