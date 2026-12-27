use super::{ParseResult, Parser};
use crate::ast::{
    BinaryOp, Block, Expr, ExprKind, FunctionItem, Item, ItemKind, Literal, Param, Stmt, StmtKind,
    TypeExpr, UnaryOp,
};
use bpc_lexer::TokenKind;

impl Parser {
    pub(super) fn parse_closure(&mut self) -> ParseResult<Expr> {
        let start = self.peek().start();
        let moved = self.at(TokenKind::Identifier)
            && self.text(self.peek()) == "move"
            && matches!(self.kind_at(1), TokenKind::Pipe | TokenKind::PipePipe);
        if moved {
            self.advance();
        }
        let mut params = Vec::new();
        if self.eat(TokenKind::PipePipe).is_none() {
            self.expect(TokenKind::Pipe, "expected | to start closure")?;
            while !self.at(TokenKind::Pipe) {
                let mutable = self.eat(TokenKind::KwMut).is_some();
                let (name, _) = self.expect_name("closure parameter needs a name")?;
                let ty = if self.eat(TokenKind::Colon).is_some() {
                    self.parse_type()?
                } else {
                    TypeExpr::Named("any".to_owned())
                };
                let _ = mutable;
                params.push(Param { name, ty });
                if self.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            self.expect(TokenKind::Pipe, "expected | after closure parameters")?;
        }
        let explicit_return = if self.eat(TokenKind::Arrow).is_some() {
            Some(self.parse_type()?)
        } else {
            None
        };
        let mut body_expr = if self.at(TokenKind::LBrace) {
            let block = self.parse_block()?;
            let span = block.span;
            Expr::new(ExprKind::Block(block), span)
        } else {
            self.parse_expr()?
        };
        let (return_type, body) = if let Some(return_type) = explicit_return {
            let body = match &mut body_expr.kind {
                ExprKind::Block(block) => block.clone(),
                _ => return_block(body_expr, self.span(start)),
            };
            (return_type, body)
        } else if let ExprKind::Block(block) = &body_expr.kind {
            (TypeExpr::Named("void".to_owned()), block.clone())
        } else {
            let inferred = infer_closure_type(&body_expr, &params);
            let block = return_block(body_expr, self.span(start));
            (inferred, block)
        };
        let span = self.span(start);
        let prefix = if moved {
            "__bpc_move_closure_"
        } else {
            "__bpc_closure_"
        };
        let name = format!("{prefix}{}", self.closure_counter);
        self.closure_counter = self.closure_counter.saturating_add(1);
        let function = FunctionItem {
            name: name.clone(),
            type_params: Vec::new(),
            const_params: Vec::new(),
            bounds: Vec::new(),
            exported: false,
            public: false,
            attributes: Vec::new(),
            params,
            return_type,
            clauses: Vec::new(),
            body,
        };
        self.pending_functions.push(Item {
            kind: ItemKind::Function(function),
            span,
        });
        Ok(Expr::new(ExprKind::Identifier(name), span))
    }
}

fn return_block(expr: Expr, span: bpc_diagnostics::ByteSpan) -> Block {
    let returned = Expr::new(ExprKind::Return(Some(Box::new(expr))), span);
    let statement = Stmt::new(StmtKind::Expr(returned), span);
    Block {
        statements: vec![statement],
        span,
    }
}

fn infer_closure_type(expr: &Expr, params: &[Param]) -> TypeExpr {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(_) | Literal::Char(_))
        | ExprKind::Sizeof(_)
        | ExprKind::Alignof(_) => TypeExpr::Named("i64".to_owned()),
        ExprKind::Literal(Literal::Float(_)) => TypeExpr::Named("f64".to_owned()),
        ExprKind::Literal(Literal::Bool(_)) => TypeExpr::Named("bool".to_owned()),
        ExprKind::Literal(Literal::String(_)) => TypeExpr::Named("string".to_owned()),
        ExprKind::Literal(Literal::Byte(_)) => TypeExpr::Named("u8".to_owned()),
        ExprKind::Identifier(name) => params.iter().find(|param| &param.name == name).map_or_else(
            || TypeExpr::Named("any".to_owned()),
            |param| param.ty.clone(),
        ),
        ExprKind::Binary { op, left, right } => match op {
            BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
            | BinaryOp::LogicalAnd
            | BinaryOp::LogicalOr => TypeExpr::Named("bool".to_owned()),
            _ => {
                let left_ty = infer_closure_type(left, params);
                if matches!(&left_ty, TypeExpr::Named(name) if name == "any") {
                    infer_closure_type(right, params)
                } else {
                    left_ty
                }
            }
        },
        ExprKind::Unary { op, operand } => match op {
            UnaryOp::Not => TypeExpr::Named("bool".to_owned()),
            UnaryOp::Negate | UnaryOp::BitNot => infer_closure_type(operand, params),
            _ => TypeExpr::Named("any".to_owned()),
        },
        ExprKind::Paren(inner) | ExprKind::Try(inner) => infer_closure_type(inner, params),
        ExprKind::Cast { target, .. } => target.clone(),
        _ => TypeExpr::Named("any".to_owned()),
    }
}
