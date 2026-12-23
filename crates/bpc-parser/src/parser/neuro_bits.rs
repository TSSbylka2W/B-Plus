use super::{ParseResult, Parser};
use crate::ast::{AssignOp, Expr, ExprKind};
use bpc_diagnostics::ByteSpan;
use std::fmt::Write;

fn bitplane_mutator(name: &str) -> bool {
    name.ends_with("_bp_set256") || name.ends_with("_bp_clear256")
}

impl Parser {
    pub(crate) fn finish_call(
        &mut self,
        callee: Expr,
        args: Vec<Expr>,
        span: ByteSpan,
    ) -> ParseResult<Expr> {
        if let Some(rewritten) = self.rewrite_bitplane_method(&callee, &args, span)? {
            return Ok(rewritten);
        }
        Ok(Expr::new(
            ExprKind::Call {
                callee: Box::new(callee),
                args,
            },
            span,
        ))
    }

    fn rewrite_bitplane_method(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        span: ByteSpan,
    ) -> ParseResult<Option<Expr>> {
        let ExprKind::Member { object, name } = &callee.kind else {
            return Ok(None);
        };
        let suffix = match (name.as_str(), args.len()) {
            ("popcnt", 0) => "popcnt256",
            ("cttz", 0) => "cttz256",
            ("set", 1) => "set256",
            ("clear", 1) => "clear256",
            ("test", 1) => "test256",
            _ => return Ok(None),
        };
        self.ensure_bitplane_helper()?;
        let helper = self.neuro_sym(&format!("bp_{suffix}"));
        let mut call_args = Vec::with_capacity(args.len() + 1);
        call_args.push((**object).clone());
        call_args.extend(args.iter().cloned());
        let mut call = self.neuro_call(&helper, call_args);
        call.span = span;
        Ok(Some(call))
    }

    pub(crate) fn finalize_stmt_expr(expr: &mut Expr) {
        let ExprKind::Call { callee, args } = &expr.kind else {
            return;
        };
        let ExprKind::Identifier(name) = &callee.kind else {
            return;
        };
        if !bitplane_mutator(name) {
            return;
        }
        let Some(target) = args.first() else {
            return;
        };
        if !is_place(target) {
            return;
        }
        let span = expr.span;
        let target = target.clone();
        let value = expr.clone();
        let assign_span = ByteSpan::saturating_new(span.start(), span.start());
        *expr = Expr::new(
            ExprKind::Assign {
                target: Box::new(target),
                op: AssignOp::Assign,
                value: Box::new(value),
            },
            assign_span,
        );
    }

    fn ensure_bitplane_helper(&mut self) -> ParseResult<()> {
        let source = self.bitplane_source();
        self.ensure_neuro_helper("bitplane_bits", &source)
    }

    fn bitplane_source(&self) -> String {
        let pop64 = self.neuro_sym("popcount64");
        let ctz64 = self.neuro_sym("cttz64");
        let popcnt = self.neuro_sym("bp_popcnt256");
        let cttz = self.neuro_sym("bp_cttz256");
        let set = self.neuro_sym("bp_set256");
        let clear = self.neuro_sym("bp_clear256");
        let test = self.neuro_sym("bp_test256");
        let mut sum256 = String::new();
        for index in 0..32 {
            let _ = writeln!(sum256, "    total += {pop64}(bytes[{index}] as u64)");
        }
        format!(
            "#[neuro]\n\
             fn {pop64}(x: u64) -> i64 {{\n\
                 var v: u64 = x\n\
                 v = v - ((v >> 1) & 0x5555555555555555)\n\
                 v = (v & 0x3333333333333333) + ((v >> 2) & 0x3333333333333333)\n\
                 v = (v + (v >> 4)) & 0x0F0F0F0F0F0F0F0F\n\
                 v = (v * 0x0101010101010101) >> 56\n\
                 return v as i64\n\
             }}\n\
             #[neuro]\n\
             fn {ctz64}(x: u64) -> i64 {{\n\
                 if x == 0 {{ return 64 }}\n\
                 var v: u64 = x\n\
                 var n: i64 = 0\n\
                 if (v & 0xFFFFFFFF) == 0 {{ n = n + 32\n v = v >> 32 }}\n\
                 if (v & 0xFFFF) == 0 {{ n = n + 16\n v = v >> 16 }}\n\
                 if (v & 0xFF) == 0 {{ n = n + 8\n v = v >> 8 }}\n\
                 if (v & 0xF) == 0 {{ n = n + 4\n v = v >> 4 }}\n\
                 if (v & 0x3) == 0 {{ n = n + 2\n v = v >> 2 }}\n\
                 if (v & 0x1) == 0 {{ n = n + 1 }}\n\
                 return n\n\
             }}\n\
             #[neuro]\n\
             fn {popcnt}(p: BitPlane<256>) -> i64 {{\n\
                 let bytes: [32]u8 = p as [32]u8\n\
                 var total: i64 = 0\n\
             {sum256}    return total\n\
             }}\n\
             #[neuro]\n\
             fn {cttz}(p: BitPlane<256>) -> i64 {{\n\
                 let bytes: [32]u8 = p as [32]u8\n\
                 var i: i64 = 0\n\
                 while i < 32 {{\n\
                     let b: u64 = bytes[i] as u64\n\
                     if b != 0 {{ return i * 8 + {ctz64}(b) }}\n\
                     i = i + 1\n\
                 }}\n\
                 return 256\n\
             }}\n\
             #[neuro]\n\
             fn {set}(p: BitPlane<256>, idx: i64) -> BitPlane<256> {{\n\
                 let bytes: [32]u8 = p as [32]u8\n\
                 var out: [32]u8 = bytes\n\
                 if idx >= 0 && idx < 256 {{\n\
                     let slot: i64 = idx >> 3\n\
                     let bit: u64 = 1 << (idx & 7)\n\
                     out[slot] = (out[slot] as u64 | bit) as u8\n\
                 }}\n\
                 return out as BitPlane<256>\n\
             }}\n\
             #[neuro]\n\
             fn {clear}(p: BitPlane<256>, idx: i64) -> BitPlane<256> {{\n\
                 let bytes: [32]u8 = p as [32]u8\n\
                 var out: [32]u8 = bytes\n\
                 if idx >= 0 && idx < 256 {{\n\
                     let slot: i64 = idx >> 3\n\
                     let bit: u64 = 1 << (idx & 7)\n\
                     out[slot] = (out[slot] as u64 & ~bit) as u8\n\
                 }}\n\
                 return out as BitPlane<256>\n\
             }}\n\
             #[neuro]\n\
             fn {test}(p: BitPlane<256>, idx: i64) -> bool {{\n\
                 if idx < 0 || idx >= 256 {{ return false }}\n\
                 let bytes: [32]u8 = p as [32]u8\n\
                 let slot: i64 = idx >> 3\n\
                 let bit: u64 = 1 << (idx & 7)\n\
                 return ((bytes[slot] as u64) & bit) != 0\n\
             }}\n"
        )
    }
}

fn is_place(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Identifier(_)
        | ExprKind::Index { .. }
        | ExprKind::Unary {
            op: crate::ast::UnaryOp::Dereference,
            ..
        } => true,
        ExprKind::Member { object, .. } => is_place(object),
        _ => false,
    }
}
