mod arena_expr;

use crate::ast::{
    Block, EntryItem, Expr, ExprKind, FireItem, FunctionItem, ImplItem, Item, ItemKind, LetKeyword,
    LetStmt, Literal, PipelineItem, StateItem, StateMember, Stmt, StmtKind, StructItem, TestItem,
    TraitItem, Transition, TypeExpr,
};
use arena_expr::{arena_capacity, is_arena_new};
use bpc_diagnostics::ByteSpan;
use std::collections::BTreeMap;

const OFFSET_PREFIX: &str = "__bpc_arena_off_";

#[derive(Clone)]
struct Arena {
    offset: String,
    capacity: u64,
}

struct Rewriter {
    next: u32,
}

pub fn desugar(program: &crate::ast::Program, base: u32) -> crate::ast::Program {
    let mut rewriter = Rewriter { next: base };
    let items = program
        .items()
        .iter()
        .map(|item| rewriter.item(item))
        .collect();
    let tests = program
        .tests()
        .iter()
        .map(|test| TestItem {
            name: test.name.clone(),
            body: rewriter.block(&test.body, &BTreeMap::new()),
            provided: test.provided.clone(),
            properties: test.properties.clone(),
        })
        .collect();
    crate::ast::Program::new(items)
        .with_tests(tests)
        .with_forbid_unsafe(program.forbid_unsafe())
        .with_allow_legacy_style(program.allow_legacy_style())
}

impl Rewriter {
    fn span(&mut self) -> ByteSpan {
        let start = self.next;
        self.next = self.next.saturating_add(2);
        ByteSpan::saturating_new(start, start.saturating_add(1))
    }

    fn ident(&mut self, name: String) -> Expr {
        Expr::new(ExprKind::Identifier(name), self.span())
    }

    fn int(&mut self, value: u64) -> Expr {
        Expr::new(
            ExprKind::Literal(Literal::Int(value.to_string())),
            self.span(),
        )
    }

    fn item(&mut self, item: &Item) -> Item {
        let kind = match &item.kind {
            ItemKind::Function(function) => {
                ItemKind::Function(self.function(function, &BTreeMap::new()))
            }
            ItemKind::Struct(item_struct) => {
                let mut item_struct: StructItem = item_struct.clone();
                for field in &mut item_struct.fields {
                    field.ty = rewrite_ty(&field.ty);
                }
                ItemKind::Struct(item_struct)
            }
            ItemKind::Enum(item_enum) => {
                let mut item_enum = item_enum.clone();
                for variant in &mut item_enum.variants {
                    variant.fields = variant.fields.iter().map(rewrite_ty).collect();
                }
                ItemKind::Enum(item_enum)
            }
            ItemKind::Trait(item_trait) => {
                let mut item_trait: TraitItem = item_trait.clone();
                for method in &mut item_trait.methods {
                    method.return_type = rewrite_ty(&method.return_type);
                    for param in &mut method.params {
                        param.ty = rewrite_ty(&param.ty);
                    }
                }
                ItemKind::Trait(item_trait)
            }
            ItemKind::Impl(item_impl) => {
                let mut item_impl: ImplItem = item_impl.clone();
                item_impl.methods = item_impl
                    .methods
                    .iter()
                    .map(|method| self.function(method, &BTreeMap::new()))
                    .collect();
                ItemKind::Impl(item_impl)
            }
            ItemKind::Entry(entry) => {
                let mut entry: EntryItem = entry.clone();
                entry.body = self.block(&entry.body, &BTreeMap::new());
                ItemKind::Entry(entry)
            }
            ItemKind::State(state) => ItemKind::State(self.state(state)),
            ItemKind::Pipeline(pipeline) => {
                let mut pipeline: PipelineItem = pipeline.clone();
                for resource in &mut pipeline.resources {
                    resource.statements = self.statements(&resource.statements, &BTreeMap::new());
                }
                for pass in &mut pipeline.passes {
                    pass.statements = self.statements(&pass.statements, &BTreeMap::new());
                }
                ItemKind::Pipeline(pipeline)
            }
            ItemKind::Fire(fire) => {
                let mut fire: FireItem = fire.clone();
                fire.args = fire
                    .args
                    .iter()
                    .map(|arg| self.expr(arg, &BTreeMap::new()))
                    .collect();
                ItemKind::Fire(fire)
            }
            ItemKind::Global(statement) => {
                let mut statement = statement.clone();
                if let StmtKind::Let(let_stmt) = &mut statement.kind {
                    if let Some(ty) = &let_stmt.ty {
                        let mapped = rewrite_ty(ty);
                        let was_arena = arena_capacity(ty).is_some();
                        let_stmt.ty = Some(mapped);
                        if was_arena && let_stmt.init.as_ref().is_some_and(is_arena_new) {
                            let_stmt.init = None;
                        } else if let Some(init) = &let_stmt.init {
                            let_stmt.init = Some(self.expr(init, &BTreeMap::new()));
                        }
                    } else if let Some(init) = &let_stmt.init {
                        let_stmt.init = Some(self.expr(init, &BTreeMap::new()));
                    }
                }
                ItemKind::Global(statement)
            }
            ItemKind::Import(import) => ItemKind::Import(import.clone()),
        };
        Item {
            kind,
            span: item.span,
        }
    }

    fn function(&mut self, function: &FunctionItem, env: &BTreeMap<String, Arena>) -> FunctionItem {
        let mut function = function.clone();
        function.return_type = rewrite_ty(&function.return_type);
        for param in &mut function.params {
            param.ty = rewrite_ty(&param.ty);
        }
        function.body = self.block(&function.body, env);
        function
    }

    fn state(&mut self, state: &StateItem) -> StateItem {
        let mut state = state.clone();
        for member in &mut state.members {
            match member {
                StateMember::Var(statement) => {
                    let mut env = BTreeMap::new();
                    let rewritten = self.statement(statement, &mut env);
                    if let Some(first) = rewritten.into_iter().next() {
                        *statement = first;
                    }
                }
                StateMember::Entry(block) | StateMember::Exit(block) => {
                    *block = self.block(block, &BTreeMap::new());
                }
                StateMember::Transition(transition) => self.transition(transition),
            }
        }
        state
    }

    fn transition(&mut self, transition: &mut Transition) {
        if let Some(timeout) = &transition.timeout {
            transition.timeout = Some(self.expr(timeout, &BTreeMap::new()));
        }
        if let Some(guard) = &transition.guard {
            transition.guard = Some(self.expr(guard, &BTreeMap::new()));
        }
        if let Some(body) = &transition.body {
            transition.body = Some(self.block(body, &BTreeMap::new()));
        }
    }
}

fn rewrite_ty(ty: &TypeExpr) -> TypeExpr {
    if let Some(capacity) = arena_capacity(ty) {
        return TypeExpr::Array {
            length: Some(capacity.to_string()),
            element: Box::new(TypeExpr::Named("u8".to_owned())),
        };
    }
    match ty {
        TypeExpr::Named(_) | TypeExpr::Range { .. } => ty.clone(),
        TypeExpr::Array { length, element } => TypeExpr::Array {
            length: length.clone(),
            element: Box::new(rewrite_ty(element)),
        },
        TypeExpr::Reference(inner) => TypeExpr::Reference(Box::new(rewrite_ty(inner))),
        TypeExpr::MutableReference(inner) => {
            TypeExpr::MutableReference(Box::new(rewrite_ty(inner)))
        }
        TypeExpr::Plastic(inner) => TypeExpr::Plastic(Box::new(rewrite_ty(inner))),
        TypeExpr::Pointer(inner) => TypeExpr::Pointer(Box::new(rewrite_ty(inner))),
        TypeExpr::Function { params, ret } => TypeExpr::Function {
            params: params.iter().map(rewrite_ty).collect(),
            ret: Box::new(rewrite_ty(ret)),
        },
    }
}

impl Rewriter {
    fn block(&mut self, block: &Block, env: &BTreeMap<String, Arena>) -> Block {
        Block {
            statements: self.statements(&block.statements, env),
            span: block.span,
        }
    }

    fn statements(&mut self, statements: &[Stmt], env: &BTreeMap<String, Arena>) -> Vec<Stmt> {
        let mut env = env.clone();
        let mut output = Vec::new();
        for statement in statements {
            output.extend(self.statement(statement, &mut env));
        }
        output
    }

    fn statement(&mut self, statement: &Stmt, env: &mut BTreeMap<String, Arena>) -> Vec<Stmt> {
        let mut statement = statement.clone();
        match &mut statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(capacity) = let_stmt.ty.as_ref().and_then(arena_capacity) {
                    let offset = format!("{OFFSET_PREFIX}{capacity}_{}", let_stmt.name);
                    let original_span = statement.span;
                    let name = let_stmt.name.clone();
                    let mut arena_let = let_stmt.clone();
                    arena_let.keyword = LetKeyword::Var;
                    arena_let.mutable = true;
                    arena_let.ty = Some(TypeExpr::Array {
                        length: Some(capacity.to_string()),
                        element: Box::new(TypeExpr::Named("u8".to_owned())),
                    });
                    if let Some(init) = &arena_let.init {
                        if is_arena_new(init) {
                            arena_let.init = None;
                        } else {
                            arena_let.init = Some(self.expr(init, env));
                        }
                    }
                    env.insert(
                        name,
                        Arena {
                            offset: offset.clone(),
                            capacity,
                        },
                    );
                    let first = Stmt::new(StmtKind::Let(arena_let), original_span);
                    let init = Some(self.int(0));
                    let offset_span = self.span();
                    let offset_let = LetStmt {
                        keyword: LetKeyword::Var,
                        keyword_span: offset_span,
                        mutable: true,
                        name: offset,
                        ty: Some(TypeExpr::Named("i64".to_owned())),
                        init,
                    };
                    let second = Stmt::new(StmtKind::Let(offset_let), offset_span);
                    return vec![first, second];
                }
                if let Some(ty) = &let_stmt.ty {
                    let mapped = rewrite_ty(ty);
                    let_stmt.ty = Some(mapped);
                }
                if let Some(init) = &let_stmt.init {
                    let rewritten = self.expr(init, env);
                    let_stmt.init = Some(rewritten);
                }
            }
            StmtKind::Expr(expr) => *expr = self.expr(expr, env),
            StmtKind::ForRange(for_range) => self.for_range(for_range, env),
            StmtKind::ForC(for_c) => self.for_c(for_c, env),
            StmtKind::While { condition, body } => {
                *condition = self.expr(condition, env);
                *body = self.block(body, env);
            }
            StmtKind::Loop(body) => *body = self.block(body, env),
        }
        vec![statement]
    }
}
