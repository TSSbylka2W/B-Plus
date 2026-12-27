use super::capabilities::Capability;
use bpc_parser::ast::{
    Block, Expr, ExprKind, FunctionItem, ItemKind, Program, SizeofOperand, Stmt, StmtKind,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Default)]
pub(super) struct Names {
    pub(super) called: BTreeSet<String>,
    pub(super) referenced: BTreeSet<String>,
}

impl Names {
    pub(super) fn collect_block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.collect_stmt(statement);
        }
    }

    pub(super) fn collect_stmt(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    self.collect_expr(init);
                }
            }
            StmtKind::Expr(expr) => self.collect_expr(expr),
            StmtKind::ForRange(for_range) => {
                self.collect_expr(&for_range.start);
                self.collect_expr(&for_range.end);
                self.collect_block(&for_range.body);
            }
            StmtKind::ForC(for_c) => {
                self.collect_stmt(&for_c.init);
                self.collect_expr(&for_c.condition);
                self.collect_stmt(&for_c.step);
                self.collect_block(&for_c.body);
            }
            StmtKind::While { condition, body } => {
                self.collect_expr(condition);
                self.collect_block(body);
            }
            StmtKind::Loop(body) => self.collect_block(body),
        }
    }

    pub(super) fn collect_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Literal(_)
            | ExprKind::Break
            | ExprKind::Continue
            | ExprKind::Return(None)
            | ExprKind::Sizeof(SizeofOperand::Type(_))
            | ExprKind::Alignof(SizeofOperand::Type(_)) => {}
            ExprKind::Identifier(name) => {
                self.referenced.insert(name.clone());
            }
            ExprKind::Call { callee, args } => {
                if let ExprKind::Identifier(name) = &callee.kind {
                    self.called.insert(name.clone());
                }
                self.collect_expr(callee);
                for arg in args {
                    self.collect_expr(arg);
                }
            }
            ExprKind::Binary { left, right, .. } => {
                self.collect_expr(left);
                self.collect_expr(right);
            }
            ExprKind::Unary { operand, .. }
            | ExprKind::Member {
                object: operand, ..
            }
            | ExprKind::Paren(operand)
            | ExprKind::Try(operand)
            | ExprKind::Return(Some(operand))
            | ExprKind::ArrayRepeat {
                element: operand, ..
            }
            | ExprKind::Cast { operand, .. } => self.collect_expr(operand),
            ExprKind::Index { object, index } => {
                self.collect_expr(object);
                self.collect_expr(index);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.collect_expr(element);
                }
            }
            ExprKind::StructLiteral { name, fields } => {
                self.referenced.insert(name.clone());
                for field in fields {
                    self.collect_expr(&field.value);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.collect_expr(condition);
                self.collect_block(then_branch);
                if let Some(branch) = else_branch {
                    self.collect_expr(branch);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.collect_expr(scrutinee);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.collect_expr(guard);
                    }
                    self.collect_expr(&arm.body);
                }
            }
            ExprKind::Block(block) => self.collect_block(block),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.collect_expr(start);
                }
                if let Some(end) = end {
                    self.collect_expr(end);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.collect_expr(target);
                self.collect_expr(value);
            }
            ExprKind::Sizeof(SizeofOperand::Expr(inner))
            | ExprKind::Alignof(SizeofOperand::Expr(inner)) => self.collect_expr(inner),
        }
    }
}

pub(super) fn reachable(
    roots: &BTreeSet<String>,
    graph: &BTreeMap<String, BTreeSet<String>>,
    excluded: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut queue: VecDeque<String> = roots
        .iter()
        .filter(|name| !excluded.contains(*name))
        .cloned()
        .collect();
    while let Some(name) = queue.pop_front() {
        if !seen.insert(name.clone()) {
            continue;
        }
        if let Some(next) = graph.get(&name) {
            for call in next {
                if !excluded.contains(call) && !seen.contains(call) {
                    queue.push_back(call.clone());
                }
            }
        }
    }
    seen
}

pub(super) fn direct_capabilities(names: &Names) -> BTreeSet<Capability> {
    let mut caps = BTreeSet::new();
    for name in &names.called {
        if let Some(cap) = Capability::from_effect(name) {
            caps.insert(cap);
        }
        if matches!(
            name.as_str(),
            "net_tcp_connect" | "net_tcp_connect_timeout" | "net_udp_send_to"
        ) {
            caps.insert(Capability::NetLocal);
        }
    }
    caps
}

pub(super) fn is_test_marked(function: &FunctionItem) -> bool {
    function.name.starts_with("__bplus_test_")
        || function
            .attributes
            .iter()
            .any(|attribute| attribute.name == "test")
}

pub(super) fn collect_global_names(program: &Program) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for item in program.items() {
        if let ItemKind::Global(statement) = &item.kind
            && let StmtKind::Let(let_stmt) = &statement.kind
        {
            names.insert(let_stmt.name.clone());
        }
    }
    names
}

pub(super) fn collect_item_roots(kind: &ItemKind, roots: &mut BTreeSet<String>) {
    match kind {
        ItemKind::Entry(entry) => {
            let mut names = Names::default();
            names.collect_block(&entry.body);
            roots.extend(names.called);
        }
        ItemKind::Fire(fire) => {
            for arg in &fire.args {
                let mut names = Names::default();
                names.collect_expr(arg);
                roots.extend(names.called);
            }
        }
        ItemKind::Pipeline(pipeline) => {
            for resource in &pipeline.resources {
                for statement in &resource.statements {
                    let mut names = Names::default();
                    names.collect_stmt(statement);
                    roots.extend(names.called);
                }
            }
            for pass in &pipeline.passes {
                for statement in &pass.statements {
                    let mut names = Names::default();
                    names.collect_stmt(statement);
                    roots.extend(names.called);
                }
            }
        }
        _ => {}
    }
}
