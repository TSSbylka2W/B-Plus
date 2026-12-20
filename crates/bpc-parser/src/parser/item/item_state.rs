use super::super::{ParseResult, Parser};
use crate::ast::{
    Expr, PipelineItem, PipelinePass, PipelineResource, StateItem, StateMember, Transition,
};

use bpc_lexer::TokenKind;

impl Parser {
    pub(super) fn parse_state(&mut self) -> ParseResult<StateItem> {
        self.expect(TokenKind::KwState, "expected state")?;
        let (name, _) = self.expect_name("state needs a name")?;
        self.expect(TokenKind::LBrace, "expected { after state name")?;
        let mut members = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated state body")?;
            }
            members.push(self.parse_state_member()?);
        }
        self.expect(TokenKind::RBrace, "expected } after state body")?;
        Ok(StateItem {
            name,
            final_state: false,
            members,
        })
    }

    pub(super) fn parse_state_member(&mut self) -> ParseResult<StateMember> {
        match self.kind() {
            TokenKind::KwVar | TokenKind::KwLet | TokenKind::KwConst => {
                Ok(StateMember::Var(self.parse_stmt()?))
            }
            TokenKind::KwEntry => {
                self.advance();
                Ok(StateMember::Entry(self.parse_block()?))
            }
            TokenKind::KwExit => {
                self.advance();
                Ok(StateMember::Exit(self.parse_block()?))
            }
            TokenKind::KwOn | TokenKind::KwAlways => {
                Ok(StateMember::Transition(self.parse_transition()?))
            }
            TokenKind::Identifier if self.text(self.peek()) == "timeout" => {
                self.advance();
                Ok(StateMember::Transition(self.parse_timeout_transition()?))
            }
            other => {
                let token = self.peek();
                self.error_at(
                    token,
                    format!("unexpected token in state: {}", other.name()),
                    "state members are var, entry, exit, on, always or timeout(ms)",
                );
                Err(())
            }
        }
    }

    fn parse_transition(&mut self) -> ParseResult<Transition> {
        let start = self.peek().start();
        let always = self.eat(TokenKind::KwAlways).is_some();
        let event = if always {
            "always".to_owned()
        } else {
            self.expect(TokenKind::KwOn, "expected on or always")?;
            self.expect_name("transition needs an event name")?.0
        };
        self.parse_transition_tail(start, event, None)
    }

    fn parse_timeout_transition(&mut self) -> ParseResult<Transition> {
        let start = self.peek().start();
        self.expect(TokenKind::LParen, "expected ( after timeout")?;
        let timeout = self.with_struct_literal(false, Self::parse_expr)?;
        self.expect(TokenKind::RParen, "expected ) after timeout duration")?;
        self.parse_transition_tail(start, "timeout".to_owned(), Some(timeout))
    }

    fn parse_transition_tail(
        &mut self,
        start: u32,
        event: String,
        timeout: Option<Expr>,
    ) -> ParseResult<Transition> {
        let guard = if self.eat(TokenKind::LBracket).is_some() {
            let expression = self.with_struct_literal(false, Self::parse_expr)?;
            self.expect(TokenKind::RBracket, "expected ] after guard expression")?;
            Some(expression)
        } else {
            None
        };
        self.expect(TokenKind::Arrow, "expected -> before target state")?;
        let target = if self.eat(TokenKind::KwSelf).is_some() {
            "Self".to_owned()
        } else {
            self.expect_name("transition needs a target state")?.0
        };
        let body = if self.at(TokenKind::LBrace) {
            Some(self.parse_block()?)
        } else {
            None
        };
        let span = self.span(start);
        Ok(Transition {
            event,
            timeout,
            guard,
            target,
            body,
            span,
        })
    }

    pub(super) fn parse_pipeline(&mut self) -> ParseResult<PipelineItem> {
        self.expect(TokenKind::KwPipeline, "expected pipeline")?;
        let (name, _) = self.expect_name("pipeline needs a name")?;
        self.expect(TokenKind::LBrace, "expected { after pipeline name")?;
        let mut resources = Vec::new();
        let mut passes = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated pipeline body")?;
            }
            let (section, section_span) = self.expect_name("expected resource or pass")?;
            let (item_name, _) = self.expect_name("pipeline section needs a name")?;
            let block = self.parse_block()?;
            match section.as_str() {
                "resource" => resources.push(PipelineResource {
                    name: item_name,
                    statements: block.statements,
                }),
                "pass" => passes.push(PipelinePass {
                    name: item_name,
                    statements: block.statements,
                }),
                _ => {
                    self.error(
                        section_span,
                        format!("unknown pipeline section {section}"),
                        "use resource or pass",
                    );
                    return Err(());
                }
            }
        }
        self.expect(TokenKind::RBrace, "expected } after pipeline body")?;
        Ok(PipelineItem {
            name,
            resources,
            passes,
        })
    }
}
