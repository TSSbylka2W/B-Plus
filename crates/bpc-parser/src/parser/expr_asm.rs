use super::{ParseResult, Parser};
use crate::ast::{Expr, ExprKind};
use bpc_lexer::TokenKind;

fn asm_intrinsic(mnemonic: &str) -> Option<(&'static str, usize)> {
    match mnemonic {
        "cli" => Some(("cli", 0)),
        "sti" => Some(("sti", 0)),
        "hlt" => Some(("hlt", 0)),
        "iretq" => Some(("iretq", 0)),
        "inb" => Some(("inb", 1)),
        "outb" => Some(("outb", 2)),
        "lgdt" => Some(("lgdt", 1)),
        "lidt" => Some(("lidt", 1)),
        "read_cr0" => Some(("read_cr0", 0)),
        "read_cr3" => Some(("read_cr3", 0)),
        "read_cr4" => Some(("read_cr4", 0)),
        "write_cr0" => Some(("write_cr0", 1)),
        "write_cr3" => Some(("write_cr3", 1)),
        "write_cr4" => Some(("write_cr4", 1)),
        _ => None,
    }
}

impl Parser {
    pub(super) fn parse_asm_macro(&mut self) -> ParseResult<Expr> {
        let start = self.peek().start();
        self.advance();
        self.advance();
        self.expect(TokenKind::LParen, "expected ( after asm!")?;
        let literal = self.peek();
        if literal.kind() != TokenKind::StringLiteral {
            self.error_at(
                literal,
                "expected an instruction string in asm!".to_owned(),
                "write `asm!(\"cli\")` or `asm!(\"outb\", port, value)`",
            );
            return Err(());
        }
        self.advance();
        let mnemonic = self.text(literal).trim_matches('"').trim().to_owned();
        let mnemonic_span = literal.span();
        let mut args = Vec::new();
        while self.eat(TokenKind::Comma).is_some() {
            args.push(self.with_struct_literal(true, Self::parse_expr)?);
        }
        self.expect(TokenKind::RParen, "expected ) after asm! operands")?;
        let Some((builtin, arity)) = asm_intrinsic(&mnemonic) else {
            self.error(
                mnemonic_span,
                format!("unknown asm! instruction `{mnemonic}`"),
                "use cli, sti, hlt, iretq, inb, outb, lgdt, lidt, read_cr0/3/4, or write_cr0/3/4",
            );
            return Err(());
        };
        if args.len() != arity {
            self.error(
                mnemonic_span,
                format!(
                    "asm! instruction `{mnemonic}` expects {arity} operand(s), found {}",
                    args.len()
                ),
                "match the x86-64 intrinsic signature",
            );
            return Err(());
        }
        let callee = Expr::new(ExprKind::Identifier(builtin.to_owned()), mnemonic_span);
        Ok(Expr::new(
            ExprKind::Call {
                callee: Box::new(callee),
                args,
            },
            self.span(start),
        ))
    }
}
