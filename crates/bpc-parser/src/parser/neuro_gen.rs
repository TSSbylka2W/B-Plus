use super::{ParseResult, Parser};
use crate::ast::{Block, Expr, ExprKind, Item, Literal, Stmt, StmtKind};
use bpc_diagnostics::ByteSpan;
use std::fmt::Write;

impl Parser {
    pub(crate) fn popcount_source(&self) -> String {
        let p64 = self.neuro_sym("popcount64");
        let p128 = self.neuro_sym("popcount128");
        let p256 = self.neuro_sym("popcount256");
        let mut sum128 = String::new();
        for index in 0..16 {
            let _ = writeln!(sum128, "    total += {p64}(bytes[{index}] as u64)");
        }
        let mut sum256 = String::new();
        for index in 0..32 {
            let _ = writeln!(sum256, "    total += {p64}(bytes[{index}] as u64)");
        }
        format!(
            "#[neuro]\n\
             fn {p64}(x: u64) -> i64 {{\n\
                 var v: u64 = x\n\
                 v = v - ((v >> 1) & 0x5555555555555555)\n\
                 v = (v & 0x3333333333333333) + ((v >> 2) & 0x3333333333333333)\n\
                 v = (v + (v >> 4)) & 0x0F0F0F0F0F0F0F0F\n\
                 v = (v * 0x0101010101010101) >> 56\n\
                 return v as i64\n\
             }}\n\
             #[neuro]\n\
             fn {p128}(p: BitPlane<128>) -> i64 {{\n\
                 let bytes: [16]u8 = p as [16]u8\n\
                 var total: i64 = 0\n\
             {sum128}    return total\n\
             }}\n\
             #[neuro]\n\
             fn {p256}(p: BitPlane<256>) -> i64 {{\n\
                 let bytes: [32]u8 = p as [32]u8\n\
                 var total: i64 = 0\n\
             {sum256}    return total\n\
             }}\n"
        )
    }

    pub(crate) fn saturation_source(&self) -> String {
        let add4 = self.neuro_sym("sat_add_u4");
        let sub4 = self.neuro_sym("sat_sub_u4");
        let add8 = self.neuro_sym("sat_add_u8");
        let sub8 = self.neuro_sym("sat_sub_u8");
        format!(
            "#[neuro]\n\
             fn {add4}(x: i64, y: i64) -> u8 {{\n\
                 var v: i64 = x + y\n\
                 if v < 0 {{ v = 0 }}\n\
                 if v > 15 {{ v = 15 }}\n\
                 return v as u8\n\
             }}\n\
             #[neuro]\n\
             fn {sub4}(x: i64, y: i64) -> u8 {{\n\
                 var v: i64 = x - y\n\
                 if v < 0 {{ v = 0 }}\n\
                 if v > 15 {{ v = 15 }}\n\
                 return v as u8\n\
             }}\n\
             #[neuro]\n\
             fn {add8}(x: i64, y: i64) -> u8 {{\n\
                 var v: i64 = x + y\n\
                 if v < 0 {{ v = 0 }}\n\
                 if v > 255 {{ v = 255 }}\n\
                 return v as u8\n\
             }}\n\
             #[neuro]\n\
             fn {sub8}(x: i64, y: i64) -> u8 {{\n\
                 var v: i64 = x - y\n\
                 if v < 0 {{ v = 0 }}\n\
                 if v > 255 {{ v = 255 }}\n\
                 return v as u8\n\
             }}\n"
        )
    }

    pub(crate) fn aer_source(&self) -> String {
        let ring = self.neuro_sym("aer_ring");
        let head = self.neuro_sym("aer_head");
        let tail = self.neuro_sym("aer_tail");
        let push = self.neuro_sym("aer_push");
        let pending = self.neuro_sym("aer_pending");
        let pop = self.neuro_sym("aer_pop");
        let ready = self.neuro_sym("aer_batch_ready");
        format!(
            "var {ring}: [1024]i64 = [0; 1024]\n\
             var {head}: i64 = 0\n\
             var {tail}: i64 = 0\n\
             #[neuro]\n\
             fn {push}(target: i64, value: i64) -> i64 {{\n\
                 let slot: i64 = {tail} & 1023\n\
                 if slot >= 0 && slot < 1024 {{\n\
                     {ring}[slot] = (target << 32) | (value & 0xFFFFFFFF)\n\
                 }}\n\
                 {tail} = {tail} + 1\n\
                 return {tail}\n\
             }}\n\
             #[neuro]\n\
             fn {pending}() -> i64 {{\n\
                 return {tail} - {head}\n\
             }}\n\
             #[neuro]\n\
             fn {pop}() -> i64 {{\n\
                 if {head} >= {tail} {{ return 0 }}\n\
                 let slot: i64 = {head} & 1023\n\
                 if slot >= 0 && slot < 1024 {{\n\
                     let event: i64 = {ring}[slot]\n\
                     {head} = {head} + 1\n\
                     return event\n\
                 }}\n\
                 {head} = {head} + 1\n\
                 return 0\n\
             }}\n\
             #[neuro]\n\
             fn {ready}() -> bool {{\n\
                 return {pending}() >= 64\n\
             }}\n"
        )
    }

    pub(crate) fn neuro_tag(&self) -> String {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self.file.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        format!("{:x}", hash & 0xFFFF_FFFF)
    }

    pub(crate) fn neuro_sym(&self, name: &str) -> String {
        format!("__neuro_{}_{}", self.neuro_tag(), name)
    }

    pub(crate) fn neuro_next_span(&mut self) -> ByteSpan {
        let start = self.neuro_span;
        self.neuro_span = self.neuro_span.saturating_add(8);
        ByteSpan::saturating_new(start, start.saturating_add(4))
    }

    pub(crate) fn ensure_neuro_helper(&mut self, key: &str, source: &str) -> ParseResult<()> {
        if !self.neuro_injected.insert(key.to_owned()) {
            return Ok(());
        }
        if let Ok(mut items) = self.inject_neuro_source(source) {
            self.pending_functions.append(&mut items);
            return Ok(());
        }
        let span = self.peek().span();
        self.error(
            span,
            format!("failed to generate neuro helper `{key}`"),
            "check the declaration that requested it",
        );
        Err(())
    }

    pub(crate) fn neuro_predict_site(&mut self) -> ParseResult<String> {
        let id = self.neuro_next_span().start();
        let pred = self.neuro_sym(&format!("pred_{id}"));
        let step = self.neuro_sym(&format!("predict_{id}"));
        let source = format!(
            "var {pred}: i64 = 0\n\
             #[neuro]\n\
             fn {step}(x: i64) -> i64 {{\n\
                 let residual: i64 = x ^ {pred}\n\
                 {pred} = x\n\
                 return residual\n\
             }}\n"
        );
        self.ensure_neuro_helper(&format!("predict_{id}"), &source)?;
        Ok(step)
    }

    pub(crate) fn inject_neuro_source(&mut self, source: &str) -> ParseResult<Vec<Item>> {
        let file = self.file.clone();
        let parsed = Self::new(source.to_owned(), file).parse().map_err(|_| ())?;
        let base = self.neuro_base;
        self.neuro_base = self.neuro_base.saturating_add(0x10000);
        let mut items = parsed.items().to_vec();
        for item in &mut items {
            crate::span_shift::shift_item(item, base);
        }
        Ok(items)
    }

    pub(crate) fn neuro_expr_int(&mut self, value: i128) -> Expr {
        Expr::new(
            ExprKind::Literal(Literal::Int(value.to_string())),
            self.neuro_next_span(),
        )
    }

    pub(crate) fn neuro_expr_ident(&mut self, name: &str) -> Expr {
        Expr::new(
            ExprKind::Identifier(name.to_owned()),
            self.neuro_next_span(),
        )
    }

    pub(crate) fn neuro_expr_bool(&mut self, value: bool) -> Expr {
        Expr::new(
            ExprKind::Literal(Literal::Bool(value)),
            self.neuro_next_span(),
        )
    }

    pub(crate) fn neuro_call(&mut self, name: &str, args: Vec<Expr>) -> Expr {
        let callee = self.neuro_expr_ident(name);
        Expr::new(
            ExprKind::Call {
                callee: Box::new(callee),
                args,
            },
            self.neuro_next_span(),
        )
    }

    pub(crate) fn neuro_stmt(&mut self, kind: StmtKind) -> Stmt {
        Stmt::new(kind, self.neuro_next_span())
    }

    pub(crate) fn neuro_block(&mut self, statements: Vec<Stmt>) -> Block {
        Block {
            statements,
            span: self.neuro_next_span(),
        }
    }

    pub(crate) fn neuro_return(&mut self, value: Expr) -> Stmt {
        let expr = Expr::new(
            ExprKind::Return(Some(Box::new(value))),
            self.neuro_next_span(),
        );
        self.neuro_stmt(StmtKind::Expr(expr))
    }
}
