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
mod neuro_soa_part1;
