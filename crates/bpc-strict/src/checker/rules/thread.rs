use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{
    Block, Expr, ExprKind, ForCStmt, ForRangeStmt, ItemKind, Program, SizeofOperand, Stmt, StmtKind,
};
use bpc_resolver::DefId;
use std::collections::{BTreeSet, HashMap};

pub struct ThreadInput<'a> {
    pub program: &'a Program,
    pub refs: &'a HashMap<ByteSpan, DefId>,
    pub globals: &'a BTreeSet<DefId>,
    pub functions: &'a BTreeSet<DefId>,
    pub function_ids: &'a HashMap<String, DefId>,
}

#[derive(Default)]
struct ThreadInfo {
    entries: BTreeSet<DefId>,
    writers: BTreeSet<DefId>,
    calls: HashMap<DefId, BTreeSet<DefId>>,
}

struct Walk<'a> {
    function: DefId,
    input: &'a ThreadInput<'a>,
    info: &'a mut ThreadInfo,
}

pub fn analyze_threads(input: &ThreadInput<'_>) -> BTreeSet<DefId> {
    let mut info = ThreadInfo::default();
    for item in input.program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        let Some(owner) = input.function_ids.get(&function.name).copied() else {
            continue;
        };
        let mut walk = Walk {
            function: owner,
            input,
            info: &mut info,
        };
        walk.block(&function.body);
    }
    forbidden_set(&info, &info.entries)
}

fn forbidden_set(info: &ThreadInfo, entries: &BTreeSet<DefId>) -> BTreeSet<DefId> {
    let mut reachable = BTreeSet::new();
    let mut pending: Vec<DefId> = entries.iter().copied().collect();
    while let Some(id) = pending.pop() {
        if !reachable.insert(id) {
            continue;
        }
        if let Some(callees) = info.calls.get(&id) {
            pending.extend(callees.iter().copied());
        }
    }
    let mut writers = info.writers.clone();
    loop {
        let before = writers.len();
        for (caller, callees) in &info.calls {
            if callees.iter().any(|callee| writers.contains(callee)) {
                writers.insert(*caller);
            }
        }
        if writers.len() == before {
            break;
        }
    }
    reachable
        .into_iter()
        .filter(|id| writers.contains(id))
        .collect()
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
                if self.root_global(target) {
                    self.info.writers.insert(self.function);
                }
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
        if let ExprKind::Identifier(name) = &callee.kind
            && name == "thread_spawn"
            && let Some(ExprKind::Identifier(target)) = args.first().map(|arg| &arg.kind)
            && let Some(id) = self.input.function_ids.get(target).copied()
        {
            self.info.entries.insert(id);
        }
        if let Some(target) = self.input.refs.get(&callee.span).copied()
            && self.input.functions.contains(&target)
        {
            self.info
                .calls
                .entry(self.function)
                .or_default()
                .insert(target);
        }
        self.expr(callee);
        for arg in args {
            self.expr(arg);
        }
    }

    fn root_global(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Identifier(_) => self
                .input
                .refs
                .get(&expr.span)
                .is_some_and(|id| self.input.globals.contains(id)),
            ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => {
                self.root_global(object)
            }
            ExprKind::Paren(inner) => self.root_global(inner),
            _ => false,
        }
    }
}
