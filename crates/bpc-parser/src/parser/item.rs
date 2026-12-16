use super::{ParseResult, Parser};
use crate::ast::{
    EntryItem, EnumItem, FireItem, FunctionItem, ImportItem, Item, ItemKind, Param, PipelineItem,
    PipelinePass, PipelineResource, StateItem, StateMember, StructItem, Transition,
};
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_item(&mut self) -> ParseResult<Item> {
        let start = self.peek().start();
        let attributes = self.parse_attributes()?;
        let _ = self.eat(TokenKind::KwPub);
        let exported = self.eat(TokenKind::KwExport).is_some();
        if !attributes.is_empty() && self.kind() != TokenKind::KwStruct {
            let span = attributes
                .first()
                .map_or_else(|| self.peek().span(), |attribute| attribute.span);
            self.error(
                span,
                "attributes are only supported on structs and fields".to_owned(),
                "move the attribute to a struct or struct field",
            );
            return Err(());
        }
        let mut kind = match self.kind() {
            TokenKind::KwFn => ItemKind::Function(self.parse_function()?),
            TokenKind::KwStruct => {
                let mut item = self.parse_struct()?;
                item.attributes = attributes;
                ItemKind::Struct(item)
            }
            TokenKind::KwEnum => ItemKind::Enum(self.parse_enum()?),
            TokenKind::KwState => ItemKind::State(self.parse_state()?),
            TokenKind::KwEntry => ItemKind::Entry(self.parse_entry()?),
            TokenKind::KwFire => ItemKind::Fire(self.parse_fire()?),
            TokenKind::KwPipeline => ItemKind::Pipeline(self.parse_pipeline()?),
            TokenKind::KwImport => ItemKind::Import(self.parse_import()?),
            TokenKind::KwLet | TokenKind::KwVar | TokenKind::KwConst => {
                ItemKind::Global(self.parse_stmt()?)
            }
            _ => {
                let token = self.peek();
                self.error_at(
                    token,
                    format!("expected item, found {}", token.kind().name()),
                    "items are fn, struct, enum, state, entry, fire, pipeline, import or global var",
                );
                return Err(());
            }
        };
        if let ItemKind::Function(function) = &mut kind {
            function.exported = exported;
        }
        Ok(Item {
            kind,
            span: self.span(start),
        })
    }

    fn parse_import(&mut self) -> ParseResult<ImportItem> {
        self.expect(TokenKind::KwImport, "expected import")?;
        let token = self.expect(
            TokenKind::StringLiteral,
            "import needs a quoted path, for example import \"lib.b+\"",
        )?;
        let path = {
            let text = self.text(token);
            text.strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'))
                .unwrap_or(text)
                .to_owned()
        };
        let _ = self.eat(TokenKind::Semicolon);
        Ok(ImportItem { path })
    }
    fn parse_function(&mut self) -> ParseResult<FunctionItem> {
        self.expect(TokenKind::KwFn, "expected fn")?;
        let (name, _) = self.expect_name("function needs a name")?;
        self.expect(TokenKind::LParen, "expected ( after function name")?;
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
        self.expect(TokenKind::RParen, "expected ) after parameters")?;
        let return_type = if self.eat(TokenKind::Arrow).is_some() {
            self.parse_type()?
        } else {
            crate::ast::TypeExpr::Named("void".to_owned())
        };
        let body = self.parse_block()?;
        Ok(FunctionItem {
            name,
            exported: false,
            params,
            return_type,
            body,
        })
    }

    fn parse_struct(&mut self) -> ParseResult<StructItem> {
        self.expect(TokenKind::KwStruct, "expected struct")?;
        let (name, _) = self.expect_name("struct needs a name")?;
        self.expect(TokenKind::LBrace, "expected { after struct name")?;
        let mut fields = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated struct body")?;
            }
            let field_start = self.peek().start();
            let attributes = self.parse_attributes()?;
            let (field_name, _) = self.expect_name("field needs a name")?;
            self.expect(TokenKind::Colon, "expected : after field name")?;
            let ty = self.parse_type()?;
            fields.push(crate::ast::FieldDef {
                name: field_name,
                ty,
                attributes,
                span: self.span(field_start),
            });
            let _ = self.eat(TokenKind::Comma);
            let _ = self.eat(TokenKind::Semicolon);
        }
        self.expect(TokenKind::RBrace, "expected } after struct fields")?;
        Ok(StructItem {
            name,
            attributes: Vec::new(),
            fields,
        })
    }

    fn parse_enum(&mut self) -> ParseResult<EnumItem> {
        self.expect(TokenKind::KwEnum, "expected enum")?;
        let (name, _) = self.expect_name("enum needs a name")?;
        self.expect(TokenKind::LBrace, "expected { after enum name")?;
        let mut variants = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated enum body")?;
            }
            let (variant, _) = self.expect_name("enum variant needs a name")?;
            variants.push(variant);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect(TokenKind::RBrace, "expected } after enum variants")?;
        Ok(EnumItem { name, variants })
    }

    fn parse_entry(&mut self) -> ParseResult<EntryItem> {
        self.expect(TokenKind::KwEntry, "expected entry")?;
        let name = if self.at(TokenKind::Identifier) {
            let (name, _) = self.expect_name("entry needs a name")?;
            name
        } else {
            "main".to_owned()
        };
        let body = self.parse_block()?;
        Ok(EntryItem { name, body })
    }

    fn parse_fire(&mut self) -> ParseResult<FireItem> {
        self.expect(TokenKind::KwFire, "expected fire")?;
        let (event, _) = self.expect_name("fire needs an event name")?;
        let args = if self.eat(TokenKind::LParen).is_some() {
            let parsed = self.parse_arguments()?;
            self.expect(TokenKind::RParen, "expected ) after event arguments")?;
            parsed
        } else {
            Vec::new()
        };
        Ok(FireItem { event, args })
    }

    fn parse_state(&mut self) -> ParseResult<StateItem> {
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
        Ok(StateItem { name, members })
    }

    fn parse_state_member(&mut self) -> ParseResult<StateMember> {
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
            other => {
                let token = self.peek();
                self.error_at(
                    token,
                    format!("unexpected token in state: {}", other.name()),
                    "state members are var, entry, exit, on or always",
                );
                Err(())
            }
        }
    }

    fn parse_transition(&mut self) -> ParseResult<Transition> {
        let always = self.eat(TokenKind::KwAlways).is_some();
        let event = if always {
            "always".to_owned()
        } else {
            self.expect(TokenKind::KwOn, "expected on or always")?;
            self.expect_name("transition needs an event name")?.0
        };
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
        Ok(Transition {
            event,
            guard,
            target,
            body,
        })
    }

    fn parse_pipeline(&mut self) -> ParseResult<PipelineItem> {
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
