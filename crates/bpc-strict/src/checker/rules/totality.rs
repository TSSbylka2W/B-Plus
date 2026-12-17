use super::Rules;
use super::totality_frame::frame_bytes_function;
use super::totality_walk::{block_has_break, collect_block_calls};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr, ExprKind, FunctionItem, ItemKind, Literal};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_STACK_FRAME_BYTES: i128 = 64 * 1024;

impl Rules<'_> {
    pub(super) fn check_totality(&mut self) {
        self.check_recursion();
    }

    fn check_recursion(&mut self) {
        let mut functions: Vec<(DefId, String, ByteSpan)> = Vec::new();
        for item in self.program.items() {
            let ItemKind::Function(function) = &item.kind else {
                continue;
            };
            let Some(id) = self.index.function_ids.get(&function.name).copied() else {
                continue;
            };
            functions.push((id, function.name.clone(), item.span));
        }
        let mut graph: BTreeMap<DefId, BTreeSet<DefId>> = BTreeMap::new();
        for item in self.program.items() {
            let ItemKind::Function(function) = &item.kind else {
                continue;
            };
            let Some(id) = self.index.function_ids.get(&function.name).copied() else {
                continue;
            };
            let mut calls = BTreeSet::new();
            collect_block_calls(&function.body, self, &mut calls);
            graph.insert(id, calls);
        }
        for (id, name, span) in functions {
            if reaches(&graph, id, id) {
                self.report(
                    "E0425",
                    format!("function `{name}` is recursive and cannot be proven to terminate"),
                    span,
                    "replace recursion with a bounded loop or pass an explicit depth budget",
                );
            }
        }
    }

    pub(super) fn check_frame_budget(&mut self, function: &FunctionItem, item_span: ByteSpan) {
        let bytes = frame_bytes_function(function, self.checked, self.resolution);
        if bytes > MAX_STACK_FRAME_BYTES {
            self.report(
                "E0426",
                format!(
                    "function stack frame needs {bytes} bytes, above the {MAX_STACK_FRAME_BYTES}-byte hard limit"
                ),
                item_span,
                "move large arrays and structs to bounded heap allocations",
            );
        }
    }

    pub(super) fn check_loop_termination(
        &mut self,
        condition: Option<&Expr>,
        body: &Block,
        span: ByteSpan,
    ) {
        let infinite = condition.is_none_or(is_true_literal);
        if infinite {
            self.check_break_reachable(body, span);
        }
    }

    pub(super) fn check_while_termination(
        &mut self,
        condition: &Expr,
        body: &Block,
        span: ByteSpan,
    ) {
        if is_true_literal(condition) {
            self.check_break_reachable(body, span);
        }
    }

    fn check_break_reachable(&mut self, body: &Block, span: ByteSpan) {
        if !block_has_break(body) {
            self.report(
                "E0425",
                "loop has no reachable `break` and cannot be proven to terminate".to_owned(),
                span,
                "add a bounded condition or a `break` guarded by a terminating condition",
            );
        }
    }

    pub(super) fn check_discarded_bool(&mut self, expr: &Expr) {
        if self.expr_ty(expr) == Ty::Bool {
            self.report(
                "E0424",
                "boolean result is discarded without being used".to_owned(),
                expr.span,
                "use the boolean in a condition, return it, or bind it to a variable",
            );
        }
    }

    pub(super) fn check_abort_builtin(&mut self, name: &str, span: ByteSpan) {
        if name == "assert" {
            self.report(
                "E0427",
                "abort mechanism `assert` is not allowed in total functions".to_owned(),
                span,
                "handle the condition with control flow or return an error status",
            );
        }
    }
}

fn reaches(graph: &BTreeMap<DefId, BTreeSet<DefId>>, start: DefId, target: DefId) -> bool {
    let Some(first) = graph.get(&start) else {
        return false;
    };
    let mut stack: Vec<DefId> = first.iter().copied().collect();
    let mut visited = BTreeSet::new();
    while let Some(node) = stack.pop() {
        if node == target {
            return true;
        }
        if !visited.insert(node) {
            continue;
        }
        if let Some(next) = graph.get(&node) {
            stack.extend(next.iter().copied());
        }
    }
    false
}

pub(super) fn is_true_literal(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Literal(Literal::Bool(true)) => true,
        ExprKind::Paren(inner) => is_true_literal(inner),
        _ => false,
    }
}
