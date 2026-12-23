use super::names::can_start_expr;
use super::{ParseResult, Parser};
use crate::ast::{
    Block, Expr, ExprKind, ForCStmt, ForRangeStmt, LetKeyword, LetStmt, Stmt, StmtKind, UnaryOp,
};
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_block(&mut self) -> ParseResult<Block> {
        self.nested(Self::parse_block_inner)
    }

    fn parse_block_inner(&mut self) -> ParseResult<Block> {
        let open = self.expect(TokenKind::LBrace, "expected { to start block")?;
        let start = open.start();
        let mut statements = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated block")?;
            }
            statements.push(self.parse_stmt()?);
        }
        let close = self.expect(TokenKind::RBrace, "expected } to close block")?;
        Ok(Block {
            statements,
            span: self.span(start).merge(close.span()),
        })
    }

    pub(crate) fn parse_stmt(&mut self) -> ParseResult<Stmt> {
        let start = self.peek().start();
        let kind = match self.kind() {
            TokenKind::KwLet | TokenKind::KwVar | TokenKind::KwConst => {
                return self.parse_let();
            }
            TokenKind::KwFor => self.parse_for()?,
            TokenKind::KwWhile => {
                self.advance();
                let condition = self.with_struct_literal(false, Self::parse_expr)?;
                let body = self.parse_block()?;
                StmtKind::While { condition, body }
            }
            TokenKind::KwLoop => {
                self.advance();
                StmtKind::Loop(self.parse_block()?)
            }
            TokenKind::Identifier
                if self.text(self.peek()) == "guard" && can_start_expr(self.kind_at(1)) =>
            {
                self.parse_guard()?
            }
            TokenKind::KwDefer if self.kind_at(1) == TokenKind::LBrace => {
                let keyword = self.advance();
                let block = self.parse_block()?;
                let block_span = block.span;
                let callee = Expr::new(ExprKind::Identifier("defer".to_owned()), keyword.span());
                let arg = Expr::new(ExprKind::Block(block), block_span);
                let _ = self.eat(TokenKind::Semicolon);
                let call = Expr::new(
                    ExprKind::Call {
                        callee: Box::new(callee),
                        args: vec![arg],
                    },
                    self.span(start),
                );
                StmtKind::Expr(call)
            }
            _ => {
                let mut expression = self.parse_expr()?;
                let _ = self.eat(TokenKind::Semicolon);
                Self::finalize_stmt_expr(&mut expression);
                StmtKind::Expr(expression)
            }
        };
        Ok(Stmt::new(kind, self.span(start)))
    }

    fn parse_guard(&mut self) -> ParseResult<StmtKind> {
        self.advance();
        let condition = self.with_struct_literal(false, Self::parse_expr)?;
        self.expect(TokenKind::KwElse, "expected else after guard condition")?;
        let block = self.parse_block()?;
        let _ = self.eat(TokenKind::Semicolon);
        let condition_span = condition.span;
        let negated = Expr::new(
            ExprKind::Unary {
                op: UnaryOp::Not,
                operand: Box::new(condition),
            },
            condition_span,
        );
        let branch_span = block.span;
        let guard = Expr::new(
            ExprKind::If {
                condition: Box::new(negated),
                then_branch: block,
                else_branch: None,
            },
            condition_span.merge(branch_span),
        );
        Ok(StmtKind::Expr(guard))
    }

    fn parse_let(&mut self) -> ParseResult<Stmt> {
        let keyword = self.advance();
        let keyword_kind = let_keyword(keyword.kind());
        let mutable = keyword_kind == LetKeyword::Var || self.eat(TokenKind::KwMut).is_some();
        let (name, _) = self.expect_name("binding needs a name")?;
        let ty = if self.eat(TokenKind::Colon).is_some() {
            Some(self.parse_type()?)
        } else {
            None
        };
        let init = if self.eat(TokenKind::Eq).is_some() {
            Some(self.parse_expr()?)
        } else {
            None
        };
        let _ = self.eat(TokenKind::Semicolon);
        Ok(Stmt::new(
            StmtKind::Let(LetStmt {
                keyword: keyword_kind,
                keyword_span: keyword.span(),
                mutable,
                name,
                ty,
                init,
            }),
            self.span(keyword.start()),
        ))
    }

    fn parse_for(&mut self) -> ParseResult<StmtKind> {
        self.expect(TokenKind::KwFor, "expected for")?;
        if self.at(TokenKind::Identifier) && self.kind_at(1) == TokenKind::KwIn {
            return self.parse_for_range();
        }
        self.parse_for_c()
    }

    fn parse_for_range(&mut self) -> ParseResult<StmtKind> {
        let (name, _) = self.expect_name("for loop needs a variable")?;
        self.expect(TokenKind::KwIn, "expected in after loop variable")?;
        let start = self.with_struct_literal(false, Self::parse_range_bound)?;
        let inclusive = if self.eat(TokenKind::DotDotEq).is_some() {
            true
        } else {
            self.expect(TokenKind::DotDot, "expected .. or ..= in range")?;
            false
        };
        let end = self.with_struct_literal(false, Self::parse_range_bound)?;
        let body = self.parse_block()?;
        Ok(StmtKind::ForRange(ForRangeStmt {
            name,
            start,
            end,
            inclusive,
            body,
        }))
    }

    fn parse_for_c(&mut self) -> ParseResult<StmtKind> {
        let init = Box::new(self.parse_for_init()?);
        self.expect(TokenKind::Semicolon, "expected ; after for initializer")?;
        let condition = self.with_struct_literal(false, Self::parse_expr)?;
        self.expect(TokenKind::Semicolon, "expected ; after for condition")?;
        let step_start = self.peek().start();
        let step_expr = self.parse_expr()?;
        let step = Box::new(Stmt::new(StmtKind::Expr(step_expr), self.span(step_start)));
        let body = self.parse_block()?;
        Ok(StmtKind::ForC(ForCStmt {
            init,
            condition,
            step,
            body,
        }))
    }

    fn parse_for_init(&mut self) -> ParseResult<Stmt> {
        let start = self.peek().start();
        if self.at_any(&[TokenKind::KwLet, TokenKind::KwVar, TokenKind::KwConst]) {
            let keyword = self.advance();
            let keyword_kind = let_keyword(keyword.kind());
            let mutable = keyword_kind == LetKeyword::Var || self.eat(TokenKind::KwMut).is_some();
            let (name, _) = self.expect_name("binding needs a name")?;
            let ty = if self.eat(TokenKind::Colon).is_some() {
                Some(self.parse_type()?)
            } else {
                None
            };
            let init = if self.eat(TokenKind::Eq).is_some() {
                Some(self.parse_expr()?)
            } else {
                None
            };
            return Ok(Stmt::new(
                StmtKind::Let(LetStmt {
                    keyword: keyword_kind,
                    keyword_span: keyword.span(),
                    mutable,
                    name,
                    ty,
                    init,
                }),
                self.span(start),
            ));
        }
        let expression = self.parse_expr()?;
        Ok(Stmt::new(StmtKind::Expr(expression), self.span(start)))
    }
}

const fn let_keyword(kind: TokenKind) -> LetKeyword {
    match kind {
        TokenKind::KwVar => LetKeyword::Var,
        TokenKind::KwConst => LetKeyword::Const,
        _ => LetKeyword::Let,
    }
}
