use super::{ParseResult, Parser};
use crate::ast::{AssignOp, BinaryOp, Expr, ExprKind};
use bpc_lexer::TokenKind;

pub(super) fn cast_i64(expr: Expr, span: bpc_diagnostics::ByteSpan) -> Expr {
    Expr::new(
        ExprKind::Cast {
            operand: Box::new(expr),
            target: crate::ast::TypeExpr::Named("i64".to_owned()),
        },
        span,
    )
}

pub(super) fn assign_op(kind: TokenKind) -> Option<AssignOp> {
    let op = match kind {
        TokenKind::Eq => AssignOp::Assign,
        TokenKind::PlusEq => AssignOp::AddAssign,
        TokenKind::MinusEq => AssignOp::SubtractAssign,
        TokenKind::StarEq => AssignOp::MultiplyAssign,
        TokenKind::SlashEq => AssignOp::DivideAssign,
        TokenKind::PercentEq => AssignOp::RemainderAssign,
        TokenKind::AmpEq => AssignOp::BitAndAssign,
        TokenKind::PipeEq => AssignOp::BitOrAssign,
        TokenKind::CaretEq => AssignOp::BitXorAssign,
        TokenKind::ShlEq => AssignOp::ShiftLeftAssign,
        TokenKind::ShrEq => AssignOp::ShiftRightAssign,
        _ => return None,
    };
    Some(op)
}

pub(super) fn binary_op(kind: TokenKind) -> Option<(BinaryOp, u8)> {
    let result = match kind {
        TokenKind::PipePipe | TokenKind::KwOr => (BinaryOp::LogicalOr, 1),
        TokenKind::AmpAmp | TokenKind::KwAnd => (BinaryOp::LogicalAnd, 2),
        TokenKind::EqEq => (BinaryOp::Equal, 3),
        TokenKind::BangEq => (BinaryOp::NotEqual, 3),
        TokenKind::Less => (BinaryOp::Less, 4),
        TokenKind::LessEq => (BinaryOp::LessEqual, 4),
        TokenKind::Greater => (BinaryOp::Greater, 4),
        TokenKind::GreaterEq => (BinaryOp::GreaterEqual, 4),
        TokenKind::Pipe => (BinaryOp::BitOr, 5),
        TokenKind::Caret => (BinaryOp::BitXor, 6),
        TokenKind::Amp => (BinaryOp::BitAnd, 7),
        TokenKind::Shl => (BinaryOp::ShiftLeft, 8),
        TokenKind::Shr => (BinaryOp::ShiftRight, 8),
        TokenKind::Plus => (BinaryOp::Add, 9),
        TokenKind::Minus => (BinaryOp::Subtract, 9),
        TokenKind::Star => (BinaryOp::Multiply, 10),
        TokenKind::Slash => (BinaryOp::Divide, 10),
        TokenKind::Percent => (BinaryOp::Remainder, 10),
        _ => return None,
    };
    Some(result)
}

pub struct ParsedArguments {
    pub expressions: Vec<Expr>,
    pub names: Option<crate::ast::NamedArguments>,
}

impl Parser {
    pub(crate) fn parse_range_bound(&mut self) -> ParseResult<Expr> {
        self.parse_binary(0)
    }

    pub(crate) fn parse_arguments(&mut self) -> ParseResult<ParsedArguments> {
        let mut expressions = Vec::new();
        let mut names = Vec::new();
        let mut any_named = false;
        while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
            let mut name = None;
            if (self.at(TokenKind::Identifier) || super::names::is_name_keyword(self.kind()))
                && self.kind_at(1) == TokenKind::Colon
            {
                let token = self.advance();
                name = Some(self.text(token).to_owned());
                self.advance();
                any_named = true;
            }
            expressions.push(self.parse_expr()?);
            names.push(name);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        let names = any_named.then_some(names);
        Ok(ParsedArguments { expressions, names })
    }
}
