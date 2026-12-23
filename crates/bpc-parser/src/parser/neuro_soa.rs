use super::neuro::int_type_bounds;
use super::{ParseResult, Parser};
use crate::ast::{Attribute, Item, ItemKind, TypeExpr};
use bpc_lexer::TokenKind;
use std::fmt::Write;

const FIELDS: [&str; 4] = ["potential", "threshold", "refractory", "last_update_tick"];

#[derive(Clone)]
struct Field {
    base: String,
    lo: i128,
    hi: i128,
    bytes: usize,
    init: String,
}

impl Field {
    fn default_for(name: &str) -> Self {
        let (base, lo, hi, bytes, init) = match name {
            "potential" => ("i16", 0, 100, 2, "0"),
            "threshold" => ("i16", -32_768, 32_767, 2, "12"),
            "refractory" => ("u16", 0, 65_535, 2, "2"),
            _ => ("u32", 0, 4_294_967_295, 4, "0"),
        };
        Self {
            base: base.to_owned(),
            lo,
            hi,
            bytes,
            init: init.to_owned(),
        }
    }

    fn from_type(ty: &TypeExpr) -> Option<Self> {
        let (base, lo, hi) = int_type_bounds(ty)?;
        let (min, max) = crate::ast::int_bounds(&base)?;
        let bytes = usize::try_from(max - min).ok()? / 8;
        Some(Self {
            base,
            lo,
            hi,
            bytes,
            init: String::new(),
        })
    }
}

struct Spec {
    count: usize,
    fields: [Field; 4],
}

impl Spec {
    fn defaults() -> Self {
        Self {
            count: 256,
            fields: [
                Field::default_for(FIELDS[0]),
                Field::default_for(FIELDS[1]),
                Field::default_for(FIELDS[2]),
                Field::default_for(FIELDS[3]),
            ],
        }
    }

    fn slot(&mut self, name: &str) -> Option<&mut Field> {
        FIELDS
            .iter()
            .position(|field| *field == name)
            .map(|i| &mut self.fields[i])
    }

    fn slots(&self) -> usize {
        let widest = self
            .fields
            .iter()
            .map(|field| field.bytes)
            .max()
            .unwrap_or(1)
            .max(1);
        let step = (64 / widest).max(1);
        self.count.div_ceil(step).max(1) * step
    }

    fn render(&self, name: &str, kind: &str) -> String {
        let slots = self.slots();
        let mut out = String::new();
        for (index, field_name) in FIELDS.iter().enumerate() {
            let field = &self.fields[index];
            let init = if field.init.is_empty() {
                "0"
            } else {
                &field.init
            };
            let _ = writeln!(
                out,
                "var {name}_{field_name}: [{slots}]{} = [{init}; {slots}]",
                field.base
            );
        }
        let _ = writeln!(out, "var {name}_clock: u32 = 0");
        let pot = &self.fields[0];
        let (lo, hi, pot_base) = (pot.lo, pot.hi, pot.base.as_str());
        let step = if kind == "column" {
            format!("{name}_step")
        } else {
            name.to_owned()
        };
        let count = self.count;
        let _ = write!(
            out,
            "#[neuro]\nfn {step}(index: i64, drive: i64) -> bool {{\n\
             \x20   var fired: bool = false\n\
             \x20   if index >= 0 && index < {count} {{\n\
             \x20       {name}_clock = {name}_clock + 1\n\
             \x20       let now: i64 = {name}_clock as i64\n\
             \x20       let last: i64 = {name}_last_update_tick[index] as i64\n\
             \x20       let refr: i64 = {name}_refractory[index] as i64\n\
             \x20       var blocked: bool = false\n\
             \x20       if last > 0 && now - last <= refr {{ blocked = true }}\n\
             \x20       if !blocked {{\n\
             \x20           var v: i64 = ({name}_potential[index] as i64) + drive\n\
             \x20           if v < {lo} {{ v = {lo} }}\n\
             \x20           if v > {hi} {{ v = {hi} }}\n\
             \x20           let threshold: i64 = {name}_threshold[index] as i64\n\
             \x20           if v >= threshold {{\n\
             \x20               {name}_potential[index] = {lo} as {pot_base}\n\
             \x20               {name}_last_update_tick[index] = now as u32\n\
             \x20               fired = true\n\
             \x20           }} else {{\n\
             \x20               {name}_potential[index] = v as {pot_base}\n\
             \x20           }}\n\
             \x20       }}\n\
             \x20   }}\n\
             \x20   return fired\n\
             }}\n"
        );
        out
    }
}

fn int_keyword(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::KwI8
            | TokenKind::KwI16
            | TokenKind::KwI32
            | TokenKind::KwI64
            | TokenKind::KwU8
            | TokenKind::KwU16
            | TokenKind::KwU32
            | TokenKind::KwU64
    )
}

impl Parser {
    pub(crate) fn soa_start(&self, column: bool) -> bool {
        if self.at(TokenKind::Colon)
            || self.at(TokenKind::LBracket)
            || (column && self.at(TokenKind::LParen))
        {
            return true;
        }
        if !self.at(TokenKind::LBrace) {
            return false;
        }
        let next = self.peek_at(1);
        next.kind() == TokenKind::Identifier && {
            let word = self.text(next);
            word == "size" || FIELDS.contains(&word)
        }
    }

    fn soa_count(&mut self, allow_parens: bool) -> ParseResult<Option<usize>> {
        let close = if self.eat(TokenKind::Colon).is_some() {
            return self.soa_count_value(None);
        } else if self.eat(TokenKind::LBracket).is_some() {
            Some(TokenKind::RBracket)
        } else if allow_parens && self.eat(TokenKind::LParen).is_some() {
            Some(TokenKind::RParen)
        } else {
            None
        };
        let Some(close) = close else {
            return Ok(None);
        };
        self.soa_count_value(Some(close))
    }

    fn soa_count_value(&mut self, close: Option<TokenKind>) -> ParseResult<Option<usize>> {
        let raw = super::neuro::parse_signed_int(self)?;
        if let Some(close) = close {
            self.expect(close, "expected closing delimiter after column size")?;
        }
        let count = usize::try_from(raw)
            .ok()
            .filter(|value| (1..=1_000_000).contains(value));
        if let Some(count) = count {
            return Ok(Some(count));
        }
        let span = self.peek().span();
        self.error(
            span,
            "column size is out of range".to_owned(),
            "use 1..=1000000",
        );
        Err(())
    }

    fn soa_expr_text(&mut self) -> ParseResult<String> {
        let expr = self.with_struct_literal(false, Self::parse_expr)?;
        Ok(self
            .source
            .get(expr.span.start() as usize..expr.span.end() as usize)
            .unwrap_or("0")
            .trim()
            .to_owned())
    }

    fn soa_field(&mut self, name: &str) -> ParseResult<Field> {
        let mut parsed: Option<Field> = None;
        let mut init = None;
        if self.eat(TokenKind::Colon).is_some() {
            if int_keyword(self.kind()) {
                let ty = self.parse_type()?;
                parsed = Field::from_type(&ty);
                if self.eat(TokenKind::Eq).is_some() {
                    init = Some(self.soa_expr_text()?);
                }
            } else {
                init = Some(self.soa_expr_text()?);
            }
        } else if int_keyword(self.kind()) {
            let ty = self.parse_type()?;
            parsed = Field::from_type(&ty);
            if self.eat(TokenKind::Eq).is_some() {
                init = Some(self.soa_expr_text()?);
            }
        } else if self.eat(TokenKind::Eq).is_some() {
            init = Some(self.soa_expr_text()?);
        } else {
            let span = self.peek().span();
            self.error(
                span,
                format!("expected value or type for `{name}`"),
                "write `threshold: i16 = 12` or `threshold: 12`",
            );
            return Err(());
        }
        let mut field = parsed.unwrap_or_else(|| Field::default_for(name));
        if let Some(text) = init {
            field.init = text;
        }
        Ok(field)
    }

    fn soa_body(&mut self, mut count: Option<usize>) -> ParseResult<Spec> {
        self.expect(TokenKind::LBrace, "expected { before column fields")?;
        let mut spec = Spec::defaults();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated column body")?;
            }
            let (name, span) = self.expect_name("column field needs a name")?;
            if name == "size" {
                let _ = self.eat(TokenKind::Colon);
                let raw = super::neuro::parse_signed_int(self)?;
                let Some(size) = usize::try_from(raw)
                    .ok()
                    .filter(|v| (1..=1_000_000).contains(v))
                else {
                    self.error(
                        span,
                        "column size is out of range".to_owned(),
                        "use 1..=1000000",
                    );
                    return Err(());
                };
                count = Some(size);
            } else {
                let field = self.soa_field(&name)?;
                let Some(slot) = spec.slot(&name) else {
                    self.error(
                        span,
                        format!("unknown column field `{name}`"),
                        "use potential, threshold, refractory, last_update_tick or size",
                    );
                    return Err(());
                };
                *slot = field;
            }
            let _ = self.eat(TokenKind::Comma);
            let _ = self.eat(TokenKind::Semicolon);
        }
        self.expect(TokenKind::RBrace, "expected } after column fields")?;
        spec.count = count.unwrap_or(spec.count);
        Ok(spec)
    }

    pub(crate) fn parse_soa_declaration(
        &mut self,
        kind: &str,
        name: &str,
        start: u32,
    ) -> ParseResult<Vec<Item>> {
        let count = self.soa_count(kind == "column")?;
        let spec = self.soa_body(count)?;
        let source = spec.render(name, kind);
        let mut items = self.inject_neuro_source(&source)?;
        let span = self.span(start);
        let soa = Attribute {
            name: "neuro_soa".to_owned(),
            arg: Some(format!("{kind}|{name}|{}", spec.count)),
            span,
        };
        for item in &mut items {
            let ItemKind::Function(function) = &mut item.kind else {
                continue;
            };
            function.attributes.push(soa.clone());
            let (attr, arg) = if kind == "soma" {
                let index = self.neuro_somas.len();
                self.neuro_somas.push(function.name.clone());
                ("neuro_soma", format!("{index}|{}", spec.count))
            } else {
                ("neuro_column", format!("{name}|{}", spec.count))
            };
            function.attributes.push(Attribute {
                name: attr.to_owned(),
                arg: Some(arg),
                span,
            });
        }
        if items.is_empty() {
            self.error(
                span,
                "failed to generate column arrays".to_owned(),
                "check column fields",
            );
            return Err(());
        }
        Ok(items)
    }
}
