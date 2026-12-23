mod item_state;

use super::item_prefix::ItemPrefix;
use super::{ParseResult, Parser};
use crate::ast::{
    EntryItem, EnumItem, EnumVariantDef, FireItem, FunctionItem, Item, ItemKind, Param, StructItem,
};
use bpc_lexer::TokenKind;

impl Parser {
    pub(crate) fn parse_item(&mut self) -> ParseResult<Item> {
        let start = self.peek().start();
        let ItemPrefix {
            attributes,
            exported,
            async_token,
            comptime_token,
            final_state,
            is_view,
        } = self.parse_item_prefix()?;
        if let Some(item) = self.parse_neuro_item()? {
            return Ok(item);
        }
        let mut kind = match self.kind() {
            TokenKind::KwFn => {
                let parsed = if async_token.is_some() {
                    self.async_depth += 1;
                    let result = self.parse_function();
                    self.async_depth -= 1;
                    result
                } else {
                    self.parse_function()
                };
                let mut item = parsed?;
                item.attributes = attributes;
                if let Some(token) = async_token {
                    item.attributes.push(crate::ast::Attribute {
                        name: "async".to_owned(),
                        arg: None,
                        span: token.span(),
                    });
                }
                if let Some(token) = comptime_token {
                    item.attributes.push(crate::ast::Attribute {
                        name: "comptime".to_owned(),
                        arg: None,
                        span: token.span(),
                    });
                }
                ItemKind::Function(item)
            }
            TokenKind::KwTrait => {
                let mut item = self.parse_trait()?;
                item.constraints.extend(attributes);
                ItemKind::Trait(item)
            }
            TokenKind::KwImpl => ItemKind::Impl(self.parse_impl()?),
            kind if self.at_leading_trait() && kind != TokenKind::KwImpl => {
                ItemKind::Trait(self.parse_leading_trait(attributes)?)
            }
            TokenKind::KwStruct => {
                let mut item = self.parse_struct()?;
                item.attributes = attributes;
                item.is_view = is_view;
                ItemKind::Struct(item)
            }
            TokenKind::Identifier
                if self.text(self.peek()) == "field"
                    && self.kind_at(1) == TokenKind::Identifier =>
            {
                let mut item = self.parse_field_item()?;
                item.attributes.extend(attributes);
                ItemKind::Struct(item)
            }
            TokenKind::KwEnum => {
                let mut item = self.parse_enum()?;
                item.attributes = attributes;
                ItemKind::Enum(item)
            }
            TokenKind::KwState => {
                let mut state = self.parse_state()?;
                state.final_state = final_state;
                ItemKind::State(state)
            }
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

    fn parse_neuro_item(&mut self) -> ParseResult<Option<Item>> {
        if self.kind() != TokenKind::Identifier {
            return Ok(None);
        }
        let word = self.text(self.peek()).to_owned();
        let item = match word.as_str() {
            "leaky" => self.parse_leaky()?,
            "soma" => self.parse_soma()?,
            "oscillator" => self.parse_oscillator()?,
            "modulator" => self.parse_modulator()?,
            "column" => {
                let mut items = self.parse_column()?;
                if items.is_empty() {
                    return Err(());
                }
                let first = items.remove(0);
                self.pending_functions.extend(items);
                first
            }
            _ => return Ok(None),
        };
        Ok(Some(item))
    }

    pub(super) fn parse_function(&mut self) -> ParseResult<FunctionItem> {
        self.expect(TokenKind::KwFn, "expected fn")?;
        let (name, _) = self.expect_name("function needs a name")?;
        let (type_params, const_params, bounds) = self.parse_bounded_type_params()?;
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
        let mut clauses = Vec::new();
        loop {
            if !self.at(TokenKind::Identifier) {
                break;
            }
            let kind = match self.text(self.peek()) {
                "requires" => crate::ast::ContractKind::Requires,
                "ensures" => crate::ast::ContractKind::Ensures,
                "decreases" => crate::ast::ContractKind::Decreases,
                _ => break,
            };
            let start = self.advance().start();
            let expr = self.with_struct_literal(false, Self::parse_expr)?;
            clauses.push(crate::ast::ContractClause {
                kind,
                expr,
                span: self.span(start),
            });
            let _ = self.eat(TokenKind::Comma);
        }
        let previous_plastic = self.collect_plastic_params(&params);
        let body = self.parse_block()?;
        self.plastic_params = previous_plastic;
        Ok(FunctionItem {
            name,
            type_params,
            const_params,
            bounds,
            exported: false,
            attributes: Vec::new(),
            params,
            return_type,
            clauses,
            body,
        })
    }

    fn parse_struct(&mut self) -> ParseResult<StructItem> {
        self.expect(TokenKind::KwStruct, "expected struct")?;
        let (name, _) = self.expect_name("struct needs a name")?;
        let (type_params, const_params) = self.parse_type_params()?;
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
                offset: None,
            });
            let _ = self.eat(TokenKind::Comma);
            let _ = self.eat(TokenKind::Semicolon);
        }
        self.expect(TokenKind::RBrace, "expected } after struct fields")?;
        Ok(StructItem {
            name,
            type_params,
            const_params,
            is_view: false,
            attributes: Vec::new(),
            fields,
        })
    }

    fn parse_enum(&mut self) -> ParseResult<EnumItem> {
        self.expect(TokenKind::KwEnum, "expected enum")?;
        let (name, _) = self.expect_name("enum needs a name")?;
        let (type_params, const_params) = self.parse_type_params()?;
        self.expect(TokenKind::LBrace, "expected { after enum name")?;
        let mut variants = Vec::new();
        while !self.at(TokenKind::RBrace) {
            if self.at(TokenKind::Eof) {
                self.expect(TokenKind::RBrace, "unterminated enum body")?;
            }
            let (variant, _) = self.expect_name("enum variant needs a name")?;
            let mut fields = Vec::new();
            if self.eat(TokenKind::LParen).is_some() {
                while !self.at(TokenKind::RParen) {
                    fields.push(self.parse_type()?);
                    if self.eat(TokenKind::Comma).is_none() {
                        break;
                    }
                }
                self.expect(TokenKind::RParen, "expected ) after variant payload")?;
            }
            variants.push(EnumVariantDef {
                name: variant,
                fields,
            });
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        self.expect(TokenKind::RBrace, "expected } after enum variants")?;
        Ok(EnumItem {
            name,
            type_params,
            const_params,
            attributes: Vec::new(),
            variants,
        })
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
}
