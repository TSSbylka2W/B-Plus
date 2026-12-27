use super::{ParseResult, Parser};
use crate::ast::{
    Attribute, BinaryOp, Block, Expr, ExprKind, FunctionItem, Item, ItemKind, LetKeyword, LetStmt,
    Literal, Param, Stmt, StmtKind, TypeExpr,
};
use bpc_lexer::TokenKind;
use std::collections::HashMap;
use std::fmt::Write;

impl Parser {
    pub(crate) fn parse_soma(&mut self) -> ParseResult<Item> {
        let start = self.peek().start();
        self.expect(TokenKind::Identifier, "expected soma")?;
        let (name, span) = self.expect_name("soma needs a name")?;
        if self.soa_start(false) {
            let mut items = self.parse_soa_declaration("soma", &name, start)?;
            let first = items.remove(0);
            self.pending_functions.extend(items);
            return Ok(first);
        }
        let (params, return_type, mut body) = if self.at(TokenKind::LParen) {
            let params = self.parse_soma_params()?;
            let return_type = if self.eat(TokenKind::Arrow).is_some() {
                self.parse_type()?
            } else {
                TypeExpr::Named("bool".to_owned())
            };
            let previous_plastic = self.collect_plastic_params(&params);
            let body = self.parse_block()?;
            self.plastic_params = previous_plastic;
            (params, return_type, body)
        } else {
            self.parse_dendritic_body()?
        };
        self.prepend_tick(&mut body);
        let spike = self.ensure_spike_helper()?;
        self.rewrite_spike_returns(&mut body, &spike);
        self.neuro_somas.push(name.clone());
        let function = FunctionItem {
            name,
            type_params: Vec::new(),
            const_params: Vec::new(),
            bounds: Vec::new(),
            exported: false,
            public: false,
            attributes: vec![
                Attribute {
                    name: "neuro".to_owned(),
                    arg: None,
                    span,
                },
                Attribute {
                    name: "neuro_soma".to_owned(),
                    arg: Some(self.neuro_somas.len().saturating_sub(1).to_string()),
                    span,
                },
            ],
            params,
            return_type,
            clauses: Vec::new(),
            body,
        };
        Ok(Item {
            kind: ItemKind::Function(function),
            span: self.span(start),
        })
    }

    fn parse_soma_params(&mut self) -> ParseResult<Vec<Param>> {
        self.expect(TokenKind::LParen, "expected ( after soma name")?;
        let mut params = Vec::new();
        while !self.at(TokenKind::RParen) {
            let (param_name, _) = self.expect_name("parameter needs a name")?;
            self.expect(TokenKind::Colon, "expected : after parameter name")?;
            let ty = self.parse_type()?;
            params.push(Param {
                name: param_name,
                ty,
            });
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect(TokenKind::RParen, "expected ) after soma parameters")?;
        Ok(params)
    }

    fn parse_dendritic_body(&mut self) -> ParseResult<(Vec<Param>, TypeExpr, Block)> {
        self.expect(TokenKind::LBrace, "expected { after soma name")?;
        let mut branches: Vec<(String, TypeExpr, i64)> = Vec::new();
        while self.at_ident_word("branch") {
            self.advance();
            let (branch, span) = self.expect_name("branch needs a name")?;
            self.expect(TokenKind::Colon, "expected : after branch name")?;
            let ty = self.parse_type()?;
            let threshold = if self.at_ident_word("threshold") {
                self.advance();
                let value = super::neuro::parse_signed_int(self)?;
                if !(0..=256).contains(&value) {
                    self.error(
                        span,
                        "branch threshold is out of range".to_owned(),
                        "use 0..=256",
                    );
                    return Err(());
                }
                i64::try_from(value).unwrap_or(256)
            } else {
                1
            };
            let _ = self.eat(TokenKind::Comma);
            let _ = self.eat(TokenKind::Semicolon);
            branches.push((branch, ty, threshold));
        }
        self.expect(TokenKind::KwFire, "expected `fire when` in soma body")?;
        self.expect(TokenKind::KwWhen, "expected when after fire")?;
        let mut condition = self.with_struct_literal(false, Self::parse_expr)?;
        let _ = self.eat(TokenKind::Semicolon);
        self.expect(TokenKind::RBrace, "expected } after soma body")?;
        let mut map = HashMap::new();
        if !branches.is_empty() {
            let source = self.popcount_source();
            self.ensure_neuro_helper("popcount", &source)?;
        }
        let pop64 = self.neuro_sym("popcount64");
        let pop128 = self.neuro_sym("popcount128");
        let pop256 = self.neuro_sym("popcount256");
        let mut params = Vec::new();
        for (name, ty, threshold) in branches {
            let rendered = ty.render();
            let pop = if rendered.contains("256") {
                pop256.clone()
            } else if rendered.contains("128") {
                pop128.clone()
            } else {
                pop64.clone()
            };
            map.insert(name.clone(), (pop, threshold));
            params.push(Param { name, ty });
        }
        self.rewrite_active(&mut condition, &map);
        let advance = self.tick_statements();
        let mut statements = advance;
        let ret = self.neuro_return(condition);
        statements.push(ret);
        let body = self.neuro_block(statements);
        Ok((params, TypeExpr::Named("bool".to_owned()), body))
    }

    fn prepend_tick(&mut self, body: &mut Block) {
        let tick = self.tick_statements();
        if tick.is_empty() {
            return;
        }
        let mut statements = tick;
        statements.append(&mut body.statements);
        body.statements = statements;
    }

    fn tick_statements(&mut self) -> Vec<Stmt> {
        let readies = self.leaky_readies();
        readies
            .into_iter()
            .map(|name| {
                let call = self.neuro_call(&name, Vec::new());
                let not_call = Expr::new(
                    ExprKind::Unary {
                        op: crate::ast::UnaryOp::Not,
                        operand: Box::new(call),
                    },
                    self.neuro_next_span(),
                );
                let false_expr = self.neuro_expr_bool(false);
                let ret = self.neuro_return(false_expr);
                let branch = self.neuro_block(vec![ret]);
                let span = self.neuro_next_span();
                let guard = Expr::new(
                    ExprKind::If {
                        condition: Box::new(not_call),
                        then_branch: branch,
                        else_branch: None,
                    },
                    span,
                );
                self.neuro_stmt(StmtKind::Expr(guard))
            })
            .collect()
    }

    fn ensure_spike_helper(&mut self) -> ParseResult<String> {
        let spike = self.neuro_sym("spike");
        let fires = self.leaky_fires();
        let mut body = String::new();
        for fire in fires {
            let _ = writeln!(body, "    {fire}()");
        }
        let source = format!(
            "#[neuro]\n\
             fn {spike}() -> bool {{\n\
             {body}    return true\n\
             }}\n"
        );
        self.ensure_neuro_helper("spike", &source)?;
        Ok(spike)
    }

    fn rewrite_active(&mut self, expr: &mut Expr, map: &HashMap<String, (String, i64)>) {
        let replacement = match &expr.kind {
            ExprKind::Member { object, name } if name == "active" => match &object.kind {
                ExprKind::Identifier(branch) => map
                    .get(branch)
                    .map(|(pop, threshold)| (branch.clone(), pop.clone(), *threshold)),
                _ => None,
            },
            _ => None,
        };
        if let Some((branch, pop, threshold)) = replacement {
            let callee_span = self.neuro_next_span();
            let arg_span = self.neuro_next_span();
            let limit_span = self.neuro_next_span();
            let callee = Expr::new(ExprKind::Identifier(pop), callee_span);
            let arg = Expr::new(ExprKind::Identifier(branch), arg_span);
            let call = Expr::new(
                ExprKind::Call {
                    callee: Box::new(callee),
                    args: vec![arg],
                },
                self.neuro_next_span(),
            );
            let limit = Expr::new(
                ExprKind::Literal(Literal::Int(threshold.to_string())),
                limit_span,
            );
            expr.kind = ExprKind::Binary {
                op: BinaryOp::GreaterEqual,
                left: Box::new(call),
                right: Box::new(limit),
            };
            return;
        }
        match &mut expr.kind {
            ExprKind::Binary { left, right, .. } => {
                self.rewrite_active(left, map);
                self.rewrite_active(right, map);
            }
            ExprKind::Unary { operand, .. } => self.rewrite_active(operand, map),
            ExprKind::Paren(inner) | ExprKind::Try(inner) => self.rewrite_active(inner, map),
            ExprKind::Call { callee, args } => {
                self.rewrite_active(callee, map);
                for arg in args {
                    self.rewrite_active(arg, map);
                }
            }
            ExprKind::Member { object, .. } => self.rewrite_active(object, map),
            ExprKind::Index { object, index } => {
                self.rewrite_active(object, map);
                self.rewrite_active(index, map);
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.rewrite_active(condition, map);
                self.rewrite_active_block(then_branch, map);
                if let Some(branch) = else_branch {
                    self.rewrite_active(branch, map);
                }
            }
            ExprKind::Block(block) => self.rewrite_active_block(block, map),
            _ => {}
        }
    }

    fn rewrite_active_block(&mut self, block: &mut Block, map: &HashMap<String, (String, i64)>) {
        for statement in &mut block.statements {
            match &mut statement.kind {
                StmtKind::Expr(expr) => self.rewrite_active(expr, map),
                StmtKind::Let(let_stmt) => {
                    if let Some(init) = &mut let_stmt.init {
                        self.rewrite_active(init, map);
                    }
                }
                _ => {}
            }
        }
    }
}

pub fn make_let(name: &str, init: Expr, span: bpc_diagnostics::ByteSpan) -> Stmt {
    Stmt::new(
        StmtKind::Let(LetStmt {
            keyword: LetKeyword::Let,
            keyword_span: span,
            mutable: false,
            name: name.to_owned(),
            ty: None,
            init: Some(init),
        }),
        span,
    )
}
