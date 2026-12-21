use super::net_rules::is_net_wait;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    Block, Expr, ExprKind, ForCStmt, ForRangeStmt, ItemKind, Program, SizeofOperand, Stmt, StmtKind,
};
use bpc_resolver::DefId;
use std::collections::{BTreeSet, HashMap};

struct Walk<'a> {
    refs: &'a HashMap<ByteSpan, DefId>,
    functions: &'a BTreeSet<DefId>,
    function_ids: &'a HashMap<String, DefId>,
    direct: bool,
    callees: BTreeSet<DefId>,
}

pub fn analyze_net_waiters(
    program: &Program,
    refs: &HashMap<ByteSpan, DefId>,
    functions: &BTreeSet<DefId>,
    function_ids: &HashMap<String, DefId>,
) -> BTreeSet<DefId> {
    let mut waits = BTreeSet::new();
    let mut calls: HashMap<DefId, BTreeSet<DefId>> = HashMap::new();
    for item in program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        let Some(owner) = function_ids.get(&function.name).copied() else {
            continue;
        };
        let mut walk = Walk {
            refs,
            functions,
            function_ids,
            direct: false,
            callees: BTreeSet::new(),
        };
        walk.block(&function.body);
        if walk.direct {
            waits.insert(owner);
        }
        if !walk.callees.is_empty() {
            calls.insert(owner, walk.callees);
        }
    }
    loop {
        let before = waits.len();
        for (caller, callees) in &calls {
            if callees.iter().any(|callee| waits.contains(callee)) {
                waits.insert(*caller);
            }
        }
        if waits.len() == before {
            break;
        }
    }
    waits
}

impl Walk<'_> {
    fn block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.stmt(statement);
        }
    }

    fn stmt(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    self.expr(init);
                }
            }
            StmtKind::Expr(expr) => self.expr(expr),
            StmtKind::ForRange(for_range) => self.for_range(for_range),
            StmtKind::ForC(for_c) => self.for_c(for_c),
            StmtKind::While { condition, body } => {
                self.expr(condition);
                self.block(body);
            }
            StmtKind::Loop(body) => self.block(body),
        }
    }

    fn for_range(&mut self, for_range: &ForRangeStmt) {
        self.expr(&for_range.start);
        self.expr(&for_range.end);
        self.block(&for_range.body);
    }

    fn for_c(&mut self, for_c: &ForCStmt) {
        self.stmt(&for_c.init);
        self.expr(&for_c.condition);
        self.stmt(&for_c.step);
        self.block(&for_c.body);
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::Unary { operand, .. } => self.expr(operand),
            ExprKind::Call { callee, args } => self.call(callee, args),
            ExprKind::Member { object, .. } => self.expr(object),
            ExprKind::Index { object, index } => {
                self.expr(object);
                self.expr(index);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.expr(element);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.expr(element),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.expr(&field.value);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.expr(condition);
                self.block(then_branch);
                if let Some(branch) = else_branch {
                    self.expr(branch);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.expr(guard);
                    }
                    self.expr(&arm.body);
                }
            }
            ExprKind::Block(block) => self.block(block),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.expr(start);
                }
                if let Some(end) = end {
                    self.expr(end);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.expr(target);
                self.expr(value);
            }
            ExprKind::Return(Some(value)) => self.expr(value),
            ExprKind::Try(inner)
            | ExprKind::Paren(inner)
            | ExprKind::Cast { operand: inner, .. } => {
                self.expr(inner);
            }
            ExprKind::Sizeof(SizeofOperand::Expr(inner))
            | ExprKind::Alignof(SizeofOperand::Expr(inner)) => self.expr(inner),
            _ => {}
        }
    }

    fn call(&mut self, callee: &Expr, args: &[Expr]) {
        if let ExprKind::Identifier(name) = &callee.kind {
            if is_net_wait(name) {
                self.direct = true;
            }
            if let Some(id) = self.function_ids.get(name).copied()
                && self.functions.contains(&id)
            {
                self.callees.insert(id);
            }
        }
        if let Some(target) = self.refs.get(&callee.span).copied()
            && self.functions.contains(&target)
        {
            self.callees.insert(target);
        }
        self.expr(callee);
        for arg in args {
            self.expr(arg);
        }
    }
}
