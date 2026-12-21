use super::Rules;
use super::capabilities::Capability;
use super::totality_walk::collect_block_calls;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Attribute, Block, Expr, ExprKind, FunctionItem, ItemKind, Stmt, StmtKind};
use bpc_resolver::DefId;
use std::collections::{BTreeMap, BTreeSet};

const ABORT_METHODS: &[&str] = &["unwrap", "expect", "panic", "unwrap_unchecked"];

struct Graph<'a> {
    edges: BTreeMap<DefId, BTreeSet<DefId>>,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl Rules<'_> {
    pub(super) fn check_traits(&mut self) {
        let graph = Graph {
            edges: call_graph(self.program, self),
            _marker: std::marker::PhantomData,
        };
        let mut issues = Vec::new();
        for item in self.program.items() {
            let ItemKind::Function(function) = &item.kind else {
                continue;
            };
            let Some(trait_name) = attribute(&function.attributes, "trait").and_then(arg) else {
                continue;
            };
            let pure = attribute(&function.attributes, "pure").is_some();
            let total = attribute(&function.attributes, "total").is_some();
            let allowed = allowed_capabilities(&function.attributes);
            let Some(id) = self.index.function_ids.get(&function.name).copied() else {
                continue;
            };
            let caps = self.capabilities.required_caps(id);
            if pure || total {
                Self::check_total_contract(function, id, &trait_name, pure, &graph, &mut issues);
            }
            if pure && !caps.is_empty() {
                let labels: Vec<&str> = caps.iter().map(|cap| cap.label()).collect();
                issues.push((
                    "E0438",
                    format!(
                        "impl of pure trait `{trait_name}` requires effect capabilities: {}",
                        labels.join(", ")
                    ),
                    function.body.span,
                    "remove network, filesystem, global and FFI effects from the implementation",
                ));
            }
            let disallowed: Vec<&str> = caps
                .iter()
                .copied()
                .filter(|cap| !allowed.contains(cap))
                .map(Capability::label)
                .collect();
            if !disallowed.is_empty()
                && (pure || attribute(&function.attributes, "capability").is_some())
            {
                issues.push((
                    "E0438",
                    format!(
                        "impl of trait `{trait_name}` uses capabilities outside its contract: {}",
                        disallowed.join(", ")
                    ),
                    function.body.span,
                    "use only capabilities granted by the trait declaration or remove the effect",
                ));
            }
        }
        for (code, message, span, help) in issues {
            self.report(code, message, span, help);
        }
    }

    fn check_total_contract(
        function: &FunctionItem,
        id: DefId,
        trait_name: &str,
        pure: bool,
        graph: &Graph<'_>,
        issues: &mut Vec<(&'static str, String, ByteSpan, &'static str)>,
    ) {
        let label = if pure { "pure" } else { "total" };
        if graph.reaches(id, id) {
            issues.push((
                "E0439",
                format!(
                    "impl of {label} trait `{trait_name}` is recursive and cannot be proven to terminate"
                ),
                function.body.span,
                "replace recursion with a bounded loop",
            ));
        }
        if let Some(span) = abort_span_block(&function.body) {
            issues.push((
                "E0439",
                format!("impl of {label} trait `{trait_name}` uses an abort or unwrap mechanism"),
                span,
                "handle failure explicitly and return a data-carrying result",
            ));
        }
    }
}

fn attribute<'a>(attributes: &'a [Attribute], name: &str) -> Option<&'a Attribute> {
    attributes.iter().find(|attribute| attribute.name == name)
}

fn arg(attribute: &Attribute) -> Option<String> {
    attribute.arg.clone()
}

fn allowed_capabilities(attributes: &[Attribute]) -> BTreeSet<Capability> {
    let mut allowed = BTreeSet::new();
    for attribute in attributes
        .iter()
        .filter(|attribute| attribute.name == "capability")
    {
        let Some(arg) = &attribute.arg else {
            continue;
        };
        for name in arg.split(',') {
            if let Some(cap) = Capability::from_type_name(name.trim()) {
                allowed.insert(cap);
            }
        }
    }
    allowed
}

fn call_graph(
    program: &bpc_parser::ast::Program,
    rules: &Rules<'_>,
) -> BTreeMap<DefId, BTreeSet<DefId>> {
    let mut graph = BTreeMap::new();
    for item in program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        let Some(id) = rules.index.function_ids.get(&function.name).copied() else {
            continue;
        };
        let mut calls = BTreeSet::new();
        collect_block_calls(&function.body, rules, &mut calls);
        graph.insert(id, calls);
    }
    graph
}

impl Graph<'_> {
    fn reaches(&self, start: DefId, target: DefId) -> bool {
        let Some(first) = self.edges.get(&start) else {
            return false;
        };
        let mut stack: Vec<DefId> = first.iter().copied().collect();
        let mut seen = BTreeSet::new();
        while let Some(node) = stack.pop() {
            if node == target {
                return true;
            }
            if !seen.insert(node) {
                continue;
            }
            if let Some(next) = self.edges.get(&node) {
                stack.extend(next.iter().copied());
            }
        }
        false
    }
}

fn abort_span_block(block: &Block) -> Option<ByteSpan> {
    block.statements.iter().find_map(abort_span_stmt)
}

fn abort_span_stmt(statement: &Stmt) -> Option<ByteSpan> {
    match &statement.kind {
        StmtKind::Let(let_stmt) => let_stmt.init.as_ref().and_then(abort_span_expr),
        StmtKind::Expr(expr) => abort_span_expr(expr),
        StmtKind::ForRange(for_range) => abort_span_expr(&for_range.start)
            .or_else(|| abort_span_expr(&for_range.end))
            .or_else(|| abort_span_block(&for_range.body)),
        StmtKind::ForC(for_c) => abort_span_stmt(&for_c.init)
            .or_else(|| abort_span_expr(&for_c.condition))
            .or_else(|| abort_span_stmt(&for_c.step))
            .or_else(|| abort_span_block(&for_c.body)),
        StmtKind::While { condition, body } => {
            abort_span_expr(condition).or_else(|| abort_span_block(body))
        }
        StmtKind::Loop(body) => abort_span_block(body),
    }
}

fn abort_span_expr(expr: &Expr) -> Option<ByteSpan> {
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            let direct = matches!(&callee.kind, ExprKind::Identifier(name) if name == "assert");
            let method = matches!(
                &callee.kind,
                ExprKind::Member { name, .. } if ABORT_METHODS.contains(&name.as_str())
            );
            if direct || method {
                return Some(expr.span);
            }
            abort_span_expr(callee).or_else(|| args.iter().find_map(abort_span_expr))
        }
        ExprKind::Binary { left, right, .. } => {
            abort_span_expr(left).or_else(|| abort_span_expr(right))
        }
        ExprKind::Unary { operand, .. } => abort_span_expr(operand),
        ExprKind::Member { object, .. } => abort_span_expr(object),
        ExprKind::Index { object, index } => {
            abort_span_expr(object).or_else(|| abort_span_expr(index))
        }
        ExprKind::Array(elements) => elements.iter().find_map(abort_span_expr),
        ExprKind::ArrayRepeat { element, .. } => abort_span_expr(element),
        ExprKind::StructLiteral { fields, .. } => fields
            .iter()
            .find_map(|field| abort_span_expr(&field.value)),
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => abort_span_expr(condition)
            .or_else(|| abort_span_block(then_branch))
            .or_else(|| else_branch.as_deref().and_then(abort_span_expr)),
        ExprKind::Match { scrutinee, arms } => abort_span_expr(scrutinee).or_else(|| {
            arms.iter().find_map(|arm| {
                arm.guard
                    .as_ref()
                    .and_then(abort_span_expr)
                    .or_else(|| abort_span_expr(&arm.body))
            })
        }),
        ExprKind::Block(block) => abort_span_block(block),
        ExprKind::Range { start, end, .. } => start
            .as_deref()
            .and_then(abort_span_expr)
            .or_else(|| end.as_deref().and_then(abort_span_expr)),
        ExprKind::Assign { target, value, .. } => {
            abort_span_expr(target).or_else(|| abort_span_expr(value))
        }
        ExprKind::Return(Some(value)) => abort_span_expr(value),
        ExprKind::Try(inner) | ExprKind::Paren(inner) | ExprKind::Cast { operand: inner, .. } => {
            abort_span_expr(inner)
        }
        _ => None,
    }
}
