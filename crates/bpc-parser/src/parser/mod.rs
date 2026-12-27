mod attr;
mod closure;
mod expr;
mod expr_asm;
mod expr_match;
mod expr_ops;
mod expr_primary;
mod expr_when;
mod fixes;
mod import_item;
mod item;
mod item_clauses;
mod item_field;
mod item_prefix;
mod item_trait;
mod names;
mod neuro;
mod neuro_bits;
mod neuro_decl;
mod neuro_gen;
mod neuro_soa;
mod neuro_soma;
mod neuro_spike;
mod pattern;
mod pipe;
mod stmt;
mod test_item;
mod ty;
mod ty_range;

use crate::ast::{Program, TestItem};
use bpc_diagnostics::{ByteSpan, Diagnostic, Fix, Severity, Stage};
use bpc_lexer::{Lexer, Token, TokenKind};
use fixes::missing_delimiter_fix;

pub type ParseResult<T> = Result<T, ()>;

const MAX_PARSE_DEPTH: usize = 128;

pub struct Parser {
    source: String,
    file: String,
    tokens: Vec<Token>,
    position: usize,
    errors: Vec<Diagnostic>,
    allow_struct_literal: bool,
    tests: Vec<TestItem>,
    pending_functions: Vec<crate::ast::Item>,
    neuro_leaky: Vec<neuro::LeakyInfo>,
    neuro_somas: Vec<String>,
    neuro_osc: Vec<(String, String)>,
    plastic_params: Vec<neuro::PlasticParam>,
    neuro_injected: std::collections::BTreeSet<String>,
    neuro_base: u32,
    neuro_span: u32,
    closure_counter: usize,
    async_depth: usize,
    depth: usize,
}

impl Parser {
    #[must_use]
    pub fn new(source: String, file: String) -> Self {
        let tokens: Vec<Token> = Lexer::new(&source, 0)
            .lex()
            .into_iter()
            .filter(|token| !token.kind().is_trivia())
            .collect();
        Self {
            source,
            file,
            tokens,
            position: 0,
            errors: Vec::new(),
            allow_struct_literal: true,
            tests: Vec::new(),
            pending_functions: Vec::new(),
            neuro_leaky: Vec::new(),
            neuro_somas: Vec::new(),
            neuro_osc: Vec::new(),
            plastic_params: Vec::new(),
            neuro_injected: std::collections::BTreeSet::new(),
            neuro_base: 0x4000_0000,
            neuro_span: 0x7000_0000,
            closure_counter: 0,
            async_depth: 0,
            depth: 0,
        }
    }

    pub(crate) fn nested<T>(
        &mut self,
        action: impl FnOnce(&mut Self) -> ParseResult<T>,
    ) -> ParseResult<T> {
        if self.depth >= MAX_PARSE_DEPTH {
            let span = self.peek().span();
            self.error_code(
                "E0002",
                span,
                "source nesting is too deep".to_owned(),
                "simplify deeply nested expressions, blocks, types or patterns",
            );
            return Err(());
        }
        self.depth += 1;
        let result = action(self);
        self.depth -= 1;
        result
    }

    pub fn parse(mut self) -> Result<Program, Vec<Diagnostic>> {
        let (forbid_unsafe, allow_legacy_style) = self.parse_inner_attributes().unwrap_or_default();
        let mut items = Vec::new();
        while !self.at(TokenKind::Eof) {
            if self.at(TokenKind::Identifier)
                && self.text(self.peek()) == "test"
                && self.kind_at(1) == TokenKind::StringLiteral
            {
                match self.parse_test() {
                    Ok(test) => self.tests.push(test),
                    Err(()) => self.recover_to_item(),
                }
                continue;
            }
            match self.parse_item() {
                Ok(item) => items.push(item),
                Err(()) => self.recover_to_item(),
            }
        }
        if self.errors.is_empty() {
            items.extend(self.pending_functions);
            Ok(Program::new(items)
                .with_tests(self.tests)
                .with_forbid_unsafe(forbid_unsafe)
                .with_allow_legacy_style(allow_legacy_style))
        } else {
            Err(self.errors)
        }
    }

    pub(crate) fn peek(&self) -> Token {
        self.peek_at(0)
    }

    pub(crate) fn peek_at(&self, offset: usize) -> Token {
        let index = self.position.saturating_add(offset);
        self.tokens
            .get(index)
            .copied()
            .or_else(|| self.tokens.last().copied())
            .unwrap_or_else(|| Token::new(TokenKind::Eof, 0, 0))
    }

    pub(crate) fn kind(&self) -> TokenKind {
        self.peek().kind()
    }

    pub(crate) fn kind_at(&self, offset: usize) -> TokenKind {
        self.peek_at(offset).kind()
    }

    pub(crate) fn at(&self, kind: TokenKind) -> bool {
        self.kind() == kind
    }

    pub(crate) fn at_any(&self, kinds: &[TokenKind]) -> bool {
        kinds.contains(&self.kind())
    }

    pub(crate) fn advance(&mut self) -> Token {
        let token = self.peek();
        if self.position < self.tokens.len().saturating_sub(1) {
            self.position += 1;
        }
        token
    }

    pub(crate) fn eat(&mut self, kind: TokenKind) -> Option<Token> {
        if self.at(kind) {
            Some(self.advance())
        } else {
            None
        }
    }

    pub(crate) fn expect(&mut self, kind: TokenKind, help: &str) -> ParseResult<Token> {
        if self.at(kind) {
            return Ok(self.advance());
        }
        let found = self.kind();
        let expected = kind.name();
        let found_name = found.name();
        let span = self.peek().span();
        let message = format!("expected {expected}, found {found_name}");
        let fix = missing_delimiter_fix(kind, span);
        self.error_with_fix(span, message, help, fix);
        Err(())
    }

    pub(crate) fn expect_name(&mut self, help: &str) -> ParseResult<(String, ByteSpan)> {
        if self.at(TokenKind::Identifier) {
            let token = self.advance();
            return Ok((self.text(token).to_owned(), token.span()));
        }
        let span = self.peek().span();
        let found = self.kind().name();
        self.error(span, format!("expected identifier, found {found}"), help);
        Err(())
    }

    pub(crate) fn text(&self, token: Token) -> &str {
        token.text(&self.source)
    }

    pub(crate) fn previous_end(&self) -> u32 {
        self.position
            .checked_sub(1)
            .and_then(|index| self.tokens.get(index))
            .map_or(0, |token| token.end())
    }

    pub(crate) fn span(&self, start: u32) -> ByteSpan {
        ByteSpan::saturating_new(start, self.previous_end().max(start))
    }

    pub(crate) fn error(&mut self, span: ByteSpan, message: String, help: &str) {
        self.error_with_fix(span, message, help, None);
    }

    pub(crate) fn error_with_fix(
        &mut self,
        span: ByteSpan,
        message: String,
        help: &str,
        fix: Option<Fix>,
    ) {
        self.error_code_with_fix("E0001", span, message, help, fix);
    }

    pub(crate) fn error_code(&mut self, code: &str, span: ByteSpan, message: String, help: &str) {
        self.error_code_with_fix(code, span, message, help, None);
    }

    fn error_code_with_fix(
        &mut self,
        code: &str,
        span: ByteSpan,
        message: String,
        help: &str,
        fix: Option<Fix>,
    ) {
        let created = Diagnostic::try_new(code, Severity::Error, Stage::Parser, message);
        if let Ok(diagnostic) = created {
            let diagnostic = diagnostic
                .with_file(self.file.clone())
                .with_span(span)
                .with_help(help);
            let diagnostic = match fix {
                Some(fix) => diagnostic.with_fix(fix),
                None => diagnostic,
            };
            self.errors.push(diagnostic);
        }
    }

    pub(crate) fn error_at(&mut self, token: Token, message: String, help: &str) {
        self.error(token.span(), message, help);
    }

    pub(crate) fn with_struct_literal<T>(
        &mut self,
        allowed: bool,
        action: impl FnOnce(&mut Self) -> ParseResult<T>,
    ) -> ParseResult<T> {
        let previous = self.allow_struct_literal;
        self.allow_struct_literal = allowed;
        let result = action(self);
        self.allow_struct_literal = previous;
        result
    }

    fn recover_to_item(&mut self) {
        while !self.at(TokenKind::Eof) {
            if self.at(TokenKind::KwFn)
                || self.at(TokenKind::KwStruct)
                || self.at(TokenKind::KwEnum)
                || self.at(TokenKind::KwTrait)
                || self.at(TokenKind::KwImpl)
                || self.at(TokenKind::KwState)
                || self.at(TokenKind::KwEntry)
                || self.at(TokenKind::KwFire)
                || self.at(TokenKind::KwPipeline)
                || self.at(TokenKind::KwImport)
            {
                return;
            }
            self.advance();
        }
    }
}
