use super::Rules;
use super::totality_frame::{frame_bytes_function, frame_bytes_statements};
use super::totality_walk::{block_has_break, collect_block_calls};
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr, ExprKind, FunctionItem, ItemKind, Literal, PipelineItem};
use bpc_resolver::DefId;
use bpc_typecheck::Ty;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_STACK_FRAME_BYTES: i128 = 64 * 1024;
pub const HOT_PATH_STACK_BYTES: i128 = 4096;
pub const MAX_RECURSION_DEPTH: i64 = 4096;

impl Rules<'_> {
    pub(super) fn check_totality(&mut self) {
        self.check_recursion();
    }

    fn check_recursion(&mut self) {
        let mut functions: Vec<(DefId, String, ByteSpan, bool)> = Vec::new();
        for item in self.program.items() {
            let ItemKind::Function(function) = &item.kind else {
                continue;
            };
            let Some(id) = self.index.function_ids.get(&function.name).copied() else {
                continue;
            };
            let total = function
                .attributes
                .iter()
                .any(|attribute| attribute.name == "total");
            let decreases = function
                .clauses
                .iter()
                .any(|clause| clause.kind == bpc_parser::ast::ContractKind::Decreases);
            let allowed = total && decreases || self.check_depth_attribute(function);
            functions.push((id, function.name.clone(), item.span, allowed));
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
        for (id, name, span, allowed) in functions {
            if !allowed && reaches(&graph, id, id) {
                self.report(
                    "E0425",
                    format!("function `{name}` is recursive and cannot be proven to terminate"),
                    span,
                    "replace recursion with a bounded loop, add `#[depth(N)]`, or add `#[total]` with `decreases(...)`",
                );
            }
        }
    }

    fn check_depth_attribute(&mut self, function: &FunctionItem) -> bool {
        let Some(attribute) = function
            .attributes
            .iter()
            .find(|attribute| attribute.name == "depth")
        else {
            return false;
        };
        let valid = attribute
            .arg
            .as_deref()
            .and_then(|arg| arg.replace('_', "").parse::<i64>().ok())
            .is_some_and(|value| (1..=MAX_RECURSION_DEPTH).contains(&value));
        if valid {
            return true;
        }
        self.report(
            "E0425",
            format!(
                "function `{}` has an invalid `#[depth(...)]` bound",
                function.name
            ),
            attribute.span,
            &format!("use `#[depth(N)]` with 1 <= N <= {MAX_RECURSION_DEPTH}"),
        );
        true
    }

    pub(super) fn check_frame_budget(&mut self, function: &FunctionItem, item_span: ByteSpan) {
        let limit = self.stack_limit(function);
        let bytes = frame_bytes_function(function, self.checked, self.resolution);
        if bytes > limit {
            let bound = if limit == MAX_STACK_FRAME_BYTES {
                format!("{MAX_STACK_FRAME_BYTES}-byte hard limit")
            } else {
                format!("{limit}-byte `#[stack_limit]` bound")
            };
            self.report(
                "E0426",
                format!("function stack frame needs {bytes} bytes, above the {bound}"),
                item_span,
                "move large arrays and structs to bounded heap allocations or raise `#[stack_limit(N)]`",
            );
        }
    }

    fn stack_limit(&mut self, function: &FunctionItem) -> i128 {
        let mut attributes = function
            .attributes
            .iter()
            .filter(|attribute| attribute.name == "stack_limit");
        let Some(attribute) = attributes.next() else {
            return if super::hot_path::is_hot_path(&function.attributes) {
                HOT_PATH_STACK_BYTES
            } else {
                MAX_STACK_FRAME_BYTES
            };
        };
        let duplicate = attributes.next().is_some();
        let value = attribute
            .arg
            .as_deref()
            .and_then(|arg| arg.replace('_', "").parse::<i128>().ok());
        match value {
            Some(limit) if !duplicate && (1..=MAX_STACK_FRAME_BYTES).contains(&limit) => limit,
            _ => {
                self.report(
                    "E0452",
                    format!(
                        "function `{}` has an invalid `#[stack_limit(...)]` bound",
                        function.name
                    ),
                    attribute.span,
                    &format!(
                        "use one `#[stack_limit(N)]` attribute with 1 <= N <= {MAX_STACK_FRAME_BYTES}"
                    ),
                );
                MAX_STACK_FRAME_BYTES
            }
        }
    }

    pub(super) fn check_pipeline_budget(&mut self, pipeline: &PipelineItem, item_span: ByteSpan) {
        for resource in &pipeline.resources {
            self.check_section_budget("resource", &resource.name, &resource.statements, item_span);
        }
        for pass in &pipeline.passes {
            self.check_section_budget("pass", &pass.name, &pass.statements, item_span);
        }
    }

    fn check_section_budget(
        &mut self,
        section: &str,
        name: &str,
        statements: &[bpc_parser::ast::Stmt],
        item_span: ByteSpan,
    ) {
        let bytes = frame_bytes_statements(statements, self.checked, self.resolution);
        if bytes > MAX_STACK_FRAME_BYTES {
            self.report(
                "E0426",
                format!(
                    "pipeline {section} `{name}` stack frame needs {bytes} bytes, above the {MAX_STACK_FRAME_BYTES}-byte hard limit"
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
        if infinite && !(self.total && self.has_decreases()) {
            self.check_break_reachable(body, span);
        }
    }

    pub(super) fn check_while_termination(
        &mut self,
        condition: &Expr,
        body: &Block,
        span: ByteSpan,
    ) {
        if is_true_literal(condition) && !(self.total && self.has_decreases()) {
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
        if self.total && name == "assert" {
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
