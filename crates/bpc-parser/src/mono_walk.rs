use super::mono::{MResult, Mono, Subst};
use crate::ast::{
    Block, EntryItem, EnumItem, EnumVariantDef, FieldDef, FireItem, ForCStmt, ForRangeStmt,
    FunctionItem, Item, ItemKind, LetStmt, Param, PipelineItem, PipelinePass, PipelineResource,
    StateItem, StateMember, Stmt, StmtKind, StructItem, Transition,
};

impl Mono<'_> {
    pub(super) fn rewrite_item(&mut self, item: &Item, subst: &Subst) -> MResult<Item> {
        let kind = match &item.kind {
            ItemKind::Function(function) => ItemKind::Function(FunctionItem {
                name: function.name.clone(),
                type_params: function.type_params.clone(),
                const_params: function.const_params.clone(),
                bounds: self.rewrite_bounds(&function.bounds, subst, item.span)?,
                exported: function.exported,
                public: function.public,
                attributes: function.attributes.clone(),
                params: function
                    .params
                    .iter()
                    .map(|param| {
                        Ok(Param {
                            name: param.name.clone(),
                            ty: self.rewrite_type(&param.ty, subst, item.span)?,
                        })
                    })
                    .collect::<MResult<Vec<_>>>()?,
                return_type: self.rewrite_type(&function.return_type, subst, item.span)?,
                clauses: function.clauses.clone(),
                body: self.rewrite_block(&function.body, subst)?,
            }),
            ItemKind::Struct(item_struct) => ItemKind::Struct(StructItem {
                name: item_struct.name.clone(),
                type_params: item_struct.type_params.clone(),
                const_params: item_struct.const_params.clone(),
                is_view: item_struct.is_view,
                attributes: item_struct.attributes.clone(),
                fields: item_struct
                    .fields
                    .iter()
                    .map(|field| {
                        Ok(FieldDef {
                            name: field.name.clone(),
                            ty: self.rewrite_type(&field.ty, subst, field.span)?,
                            attributes: field.attributes.clone(),
                            span: field.span,
                            offset: field.offset,
                        })
                    })
                    .collect::<MResult<Vec<_>>>()?,
            }),
            ItemKind::Enum(item_enum) => ItemKind::Enum(EnumItem {
                name: item_enum.name.clone(),
                type_params: item_enum.type_params.clone(),
                const_params: item_enum.const_params.clone(),
                attributes: item_enum.attributes.clone(),
                variants: item_enum
                    .variants
                    .iter()
                    .map(|variant| {
                        Ok(EnumVariantDef {
                            name: variant.name.clone(),
                            fields: variant
                                .fields
                                .iter()
                                .map(|field| self.rewrite_type(field, subst, item.span))
                                .collect::<MResult<Vec<_>>>()?,
                        })
                    })
                    .collect::<MResult<Vec<_>>>()?,
            }),
            ItemKind::State(state) => ItemKind::State(self.rewrite_state(state, subst, item.span)?),
            ItemKind::Entry(entry) => ItemKind::Entry(EntryItem {
                name: entry.name.clone(),
                body: self.rewrite_block(&entry.body, subst)?,
            }),
            ItemKind::Fire(fire) => ItemKind::Fire(FireItem {
                event: fire.event.clone(),
                args: fire
                    .args
                    .iter()
                    .map(|arg| self.rewrite_expr(arg, subst))
                    .collect::<MResult<Vec<_>>>()?,
            }),
            ItemKind::Pipeline(pipeline) => {
                ItemKind::Pipeline(self.rewrite_pipeline(pipeline, subst)?)
            }
            ItemKind::Import(import) => ItemKind::Import(import.clone()),
            ItemKind::Global(stmt) => ItemKind::Global(self.rewrite_stmt(stmt, subst)?),
            ItemKind::Trait(item_trait) => ItemKind::Trait(item_trait.clone()),
            ItemKind::Impl(item_impl) => {
                ItemKind::Impl(self.rewrite_impl(item_impl, subst, item.span)?)
            }
        };
        Ok(Item {
            kind,
            span: item.span,
        })
    }

    pub(super) fn rewrite_impl(
        &mut self,
        item_impl: &crate::ast::ImplItem,
        subst: &Subst,
        span: bpc_diagnostics::ByteSpan,
    ) -> MResult<crate::ast::ImplItem> {
        let self_ty = crate::ast::TypeExpr::Named(item_impl.type_name.clone());
        let type_name = self.rewrite_type(&self_ty, subst, span)?.render();
        let mut methods = Vec::new();
        for method in &item_impl.methods {
            let mut rewritten = method.clone();
            rewritten.params = method
                .params
                .iter()
                .map(|param| {
                    Ok(Param {
                        name: param.name.clone(),
                        ty: self.rewrite_type(&param.ty, subst, method.body.span)?,
                    })
                })
                .collect::<MResult<Vec<_>>>()?;
            rewritten.return_type =
                self.rewrite_type(&method.return_type, subst, method.body.span)?;
            rewritten.body = self.rewrite_block(&method.body, subst)?;
            methods.push(rewritten);
        }
        Ok(crate::ast::ImplItem {
            trait_name: item_impl.trait_name.clone(),
            type_name,
            type_params: item_impl.type_params.clone(),
            bounds: self.rewrite_bounds(&item_impl.bounds, subst, span)?,
            types: item_impl
                .types
                .iter()
                .map(|binding| {
                    Ok(crate::ast::AssocTypeBinding {
                        name: binding.name.clone(),
                        ty: self.rewrite_type(&binding.ty, subst, binding.span)?,
                        span: binding.span,
                    })
                })
                .collect::<MResult<Vec<_>>>()?,
            methods,
        })
    }

    fn rewrite_state(
        &mut self,
        state: &StateItem,
        subst: &Subst,
        span: bpc_diagnostics::ByteSpan,
    ) -> MResult<StateItem> {
        let mut members = Vec::new();
        for member in &state.members {
            let rewritten = match member {
                StateMember::Var(stmt) => StateMember::Var(self.rewrite_stmt(stmt, subst)?),
                StateMember::Entry(block) => StateMember::Entry(self.rewrite_block(block, subst)?),
                StateMember::Exit(block) => StateMember::Exit(self.rewrite_block(block, subst)?),
                StateMember::Transition(transition) => {
                    StateMember::Transition(self.rewrite_transition(transition, subst, span)?)
                }
            };
            members.push(rewritten);
        }
        Ok(StateItem {
            name: state.name.clone(),
            final_state: state.final_state,
            members,
        })
    }

    fn rewrite_transition(
        &mut self,
        transition: &Transition,
        subst: &Subst,
        span: bpc_diagnostics::ByteSpan,
    ) -> MResult<Transition> {
        let timeout = match &transition.timeout {
            Some(timeout) => Some(self.rewrite_expr(timeout, subst)?),
            None => None,
        };
        let guard = match &transition.guard {
            Some(guard) => Some(self.rewrite_expr(guard, subst)?),
            None => None,
        };
        let body = match &transition.body {
            Some(body) => Some(self.rewrite_block(body, subst)?),
            None => None,
        };
        let _ = span;
        Ok(Transition {
            event: transition.event.clone(),
            timeout,
            guard,
            target: transition.target.clone(),
            body,
            span: transition.span,
        })
    }

    fn rewrite_pipeline(
        &mut self,
        pipeline: &PipelineItem,
        subst: &Subst,
    ) -> MResult<PipelineItem> {
        let mut resources = Vec::new();
        for resource in &pipeline.resources {
            resources.push(PipelineResource {
                name: resource.name.clone(),
                statements: self.rewrite_statements(&resource.statements, subst)?,
            });
        }
        let mut passes = Vec::new();
        for pass in &pipeline.passes {
            passes.push(PipelinePass {
                name: pass.name.clone(),
                statements: self.rewrite_statements(&pass.statements, subst)?,
            });
        }
        Ok(PipelineItem {
            name: pipeline.name.clone(),
            resources,
            passes,
        })
    }

    pub(super) fn rewrite_block(&mut self, block: &Block, subst: &Subst) -> MResult<Block> {
        Ok(Block {
            statements: self.rewrite_statements(&block.statements, subst)?,
            span: block.span,
        })
    }

    fn rewrite_statements(&mut self, statements: &[Stmt], subst: &Subst) -> MResult<Vec<Stmt>> {
        statements
            .iter()
            .map(|statement| self.rewrite_stmt(statement, subst))
            .collect()
    }

    fn rewrite_stmt(&mut self, stmt: &Stmt, subst: &Subst) -> MResult<Stmt> {
        let kind = match &stmt.kind {
            StmtKind::Let(let_stmt) => StmtKind::Let(LetStmt {
                keyword: let_stmt.keyword,
                keyword_span: let_stmt.keyword_span,
                mutable: let_stmt.mutable,
                name: let_stmt.name.clone(),
                ty: match &let_stmt.ty {
                    Some(ty) => Some(self.rewrite_type(ty, subst, stmt.span)?),
                    None => None,
                },
                init: match &let_stmt.init {
                    Some(init) => Some(self.rewrite_expr(init, subst)?),
                    None => None,
                },
            }),
            StmtKind::Expr(expr) => StmtKind::Expr(self.rewrite_expr(expr, subst)?),
            StmtKind::ForRange(for_range) => StmtKind::ForRange(ForRangeStmt {
                name: for_range.name.clone(),
                start: self.rewrite_expr(&for_range.start, subst)?,
                end: self.rewrite_expr(&for_range.end, subst)?,
                inclusive: for_range.inclusive,
                body: self.rewrite_block(&for_range.body, subst)?,
            }),
            StmtKind::ForC(for_c) => StmtKind::ForC(ForCStmt {
                init: Box::new(self.rewrite_stmt(&for_c.init, subst)?),
                condition: self.rewrite_expr(&for_c.condition, subst)?,
                step: Box::new(self.rewrite_stmt(&for_c.step, subst)?),
                body: self.rewrite_block(&for_c.body, subst)?,
            }),
            StmtKind::While { condition, body } => StmtKind::While {
                condition: self.rewrite_expr(condition, subst)?,
                body: self.rewrite_block(body, subst)?,
            },
            StmtKind::Loop(body) => StmtKind::Loop(self.rewrite_block(body, subst)?),
        };
        Ok(Stmt::new(kind, stmt.span))
    }
}
