mod infer;
mod special;
mod stmt;
mod walk;

use crate::ast::{
    Expr, ExprKind, FunctionItem, Item, ItemKind, LetKeyword, LetStmt, Param, Stmt, StmtKind,
    TestItem, TypeExpr,
};
use crate::closures_scan::free_identifiers;
use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};
use std::collections::BTreeMap;

const MOVE_PREFIX: &str = "__bpc_move_closure_";

struct Spans {
    next: u32,
}

impl Spans {
    const fn new(start: u32) -> Self {
        Self { next: start }
    }

    fn span(&mut self) -> ByteSpan {
        let start = self.next;
        self.next = self.next.saturating_add(2);
        ByteSpan::saturating_new(start, start.saturating_add(1))
    }

    fn expr(&mut self, kind: ExprKind) -> Expr {
        Expr::new(kind, self.span())
    }

    fn ident(&mut self, name: &str) -> Expr {
        self.expr(ExprKind::Identifier(name.to_owned()))
    }
}

#[derive(Clone)]
struct ClosureValue {
    function: String,
    captures: Vec<Expr>,
}

#[derive(Clone)]
enum Binding {
    Value(TypeExpr),
    Closure(ClosureValue),
}

type Env = Vec<BTreeMap<String, Binding>>;

struct Context<'a> {
    file: &'a str,
    closures: BTreeMap<String, FunctionItem>,
    functions: BTreeMap<String, FunctionItem>,
    generated: Vec<Item>,
    capture_params: BTreeMap<String, Vec<Param>>,
    errors: Vec<Diagnostic>,
    spans: Spans,
    counter: usize,
}

pub fn expand(
    mut items: Vec<Item>,
    mut tests: Vec<TestItem>,
    file: &str,
) -> Result<(Vec<Item>, Vec<TestItem>), Vec<Diagnostic>> {
    let functions: BTreeMap<String, FunctionItem> = items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Function(function) if !function.name.starts_with(MOVE_PREFIX) => {
                Some((function.name.clone(), function.clone()))
            }
            _ => None,
        })
        .collect();
    let closures: BTreeMap<String, FunctionItem> = items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Function(function) if function.name.starts_with(MOVE_PREFIX) => {
                Some((function.name.clone(), function.clone()))
            }
            _ => None,
        })
        .collect();
    if closures.is_empty() {
        return Ok((items, tests));
    }
    let start = max_span(&items, &tests).saturating_add(2);
    let mut context = Context {
        file,
        closures,
        functions,
        generated: Vec::new(),
        capture_params: BTreeMap::new(),
        errors: Vec::new(),
        spans: Spans::new(start),
        counter: 0,
    };
    for item in &mut items {
        match &mut item.kind {
            ItemKind::Function(function) if !function.name.starts_with(MOVE_PREFIX) => {
                context.visit_function(function);
            }
            ItemKind::Impl(item_impl) => {
                for method in &mut item_impl.methods {
                    context.visit_function(method);
                }
            }
            _ => {}
        }
    }
    for test in &mut tests {
        let mut env = vec![BTreeMap::new()];
        context.walk_scope(&mut test.body, &mut env);
    }
    if !context.errors.is_empty() {
        return Err(context.errors);
    }
    items.extend(context.generated);
    for item in &mut items {
        if let ItemKind::Function(function) = &mut item.kind
            && let Some(extra) = context.capture_params.get(&function.name)
        {
            function.params.extend(extra.clone());
        }
    }
    Ok((items, tests))
}

fn max_span(items: &[Item], tests: &[TestItem]) -> u32 {
    let mut end = 0_u32;
    for item in items {
        end = end.max(item.span.end());
    }
    for test in tests {
        end = end.max(test.body.span.end());
    }
    end
}

impl Context<'_> {
    fn error(&mut self, span: ByteSpan, message: String) {
        if let Ok(diagnostic) =
            Diagnostic::try_new("E0001", Severity::Error, Stage::Parser, message)
        {
            self.errors.push(
                diagnostic
                    .with_file(self.file.to_owned())
                    .with_span(span)
                    .with_help(
                        "capturing closures must be bound with let and called directly, or passed to a user-defined function",
                    ),
            );
        }
    }

    fn visit_function(&mut self, function: &mut FunctionItem) {
        let mut env = vec![BTreeMap::new()];
        for param in &function.params {
            env[0].insert(param.name.clone(), Binding::Value(param.ty.clone()));
        }
        self.walk_scope(&mut function.body, &mut env);
    }

    fn next_cap_name(&mut self) -> String {
        let name = format!("__bpc_cap_{}", self.counter);
        self.counter = self.counter.saturating_add(1);
        name
    }

    fn next_special_name(&mut self) -> String {
        let name = format!("__bpc_closure_special_{}", self.counter);
        self.counter = self.counter.saturating_add(1);
        name
    }

    pub fn capture_literal(
        &mut self,
        function_name: &str,
        env: &mut Env,
        prelude: &mut Vec<Stmt>,
        snapshot: bool,
    ) -> Option<ClosureValue> {
        let function = self.closures.get(function_name)?.clone();
        let free = free_identifiers(&function);
        let mut captures = Vec::new();
        let mut params = Vec::new();
        for name in free {
            let Some(Binding::Value(ty)) = lookup(env, &name) else {
                continue;
            };
            let value = if snapshot {
                let cap = self.next_cap_name();
                let span = self.spans.span();
                let init = self.spans.ident(&name);
                let let_stmt = LetStmt {
                    keyword: LetKeyword::Let,
                    keyword_span: span,
                    mutable: false,
                    name: cap.clone(),
                    ty: Some(ty.clone()),
                    init: Some(init),
                };
                prelude.push(Stmt::new(StmtKind::Let(let_stmt), span));
                if let Some(scope) = env.last_mut() {
                    scope.insert(cap.clone(), Binding::Value(ty.clone()));
                }
                self.spans.ident(&cap)
            } else {
                self.spans.ident(&name)
            };
            captures.push(value);
            params.push(Param { name, ty });
        }
        if captures.is_empty() {
            return None;
        }
        self.capture_params
            .entry(function_name.to_owned())
            .or_insert(params);
        Some(ClosureValue {
            function: function_name.to_owned(),
            captures,
        })
    }
}

fn lookup(env: &Env, name: &str) -> Option<Binding> {
    env.iter().rev().find_map(|scope| scope.get(name).cloned())
}
