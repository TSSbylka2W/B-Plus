use crate::ast::{Block, Expr, ExprKind, FunctionItem, Pattern, SizeofOperand, Stmt, StmtKind};
use std::collections::BTreeSet;

pub fn free_identifiers(function: &FunctionItem) -> Vec<String> {
    let mut scan = Scan {
        bound: function
            .params
            .iter()
            .map(|param| param.name.clone())
            .collect(),
        seen: Vec::new(),
        seen_set: BTreeSet::new(),
    };
    scan.collect_block(&function.body);
    scan.walk_block(&function.body);
    scan.seen
}

struct Scan {
    bound: BTreeSet<String>,
    seen: Vec<String>,
    seen_set: BTreeSet<String>,
}

impl Scan {
    fn collect_block(&mut self, block: &Block) {
        for statement in &block.statements {
            match &statement.kind {
                StmtKind::Let(let_stmt) => {
                    self.bound.insert(let_stmt.name.clone());
                    if let Some(init) = &let_stmt.init {
                        self.collect_expr(init);
                    }
                }
                StmtKind::Expr(expr) => self.collect_expr(expr),
                StmtKind::ForRange(for_range) => {
                    self.bound.insert(for_range.name.clone());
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
    }

    fn collect_stmt(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                self.bound.insert(let_stmt.name.clone());
                if let Some(init) = &let_stmt.init {
                    self.collect_expr(init);
                }
            }
            StmtKind::Expr(expr) => self.collect_expr(expr),
            StmtKind::ForRange(for_range) => {
                self.bound.insert(for_range.name.clone());
                self.collect_block(&for_range.body);
            }
            StmtKind::ForC(for_c) => {
                self.collect_stmt(&for_c.init);
                self.collect_block(&for_c.body);
            }
            StmtKind::While { body, .. } | StmtKind::Loop(body) => self.collect_block(body),
        }
    }

    fn collect_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Binary { left, right, .. } => {
                self.collect_expr(left);
                self.collect_expr(right);
            }
            ExprKind::Unary { operand, .. }
            | ExprKind::Member {
                object: operand, ..
            }
            | ExprKind::Try(operand)
            | ExprKind::Cast { operand, .. } => self.collect_expr(operand),
            ExprKind::Call { callee, args } => {
                self.collect_expr(callee);
                for arg in args {
                    self.collect_expr(arg);
                }
            }
            ExprKind::Index { object, index } => {
                self.collect_expr(object);
                self.collect_expr(index);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.collect_expr(element);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.collect_expr(element),
            ExprKind::StructLiteral { fields, .. } => {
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
                    self.collect_pattern(&arm.pattern);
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
            ExprKind::Return(Some(inner))
            | ExprKind::Sizeof(SizeofOperand::Expr(inner))
            | ExprKind::Alignof(SizeofOperand::Expr(inner))
            | ExprKind::Paren(inner) => self.collect_expr(inner),
            _ => {}
        }
    }

    fn collect_pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Identifier(name) => {
                self.bound.insert(name.clone());
            }
            Pattern::Variant { fields, .. } => {
                for field in fields {
                    self.collect_pattern(field);
                }
            }
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Path(_) => {}
        }
    }

    fn walk_block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.walk_stmt(statement);
        }
    }

    fn walk_stmt(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    self.walk_expr(init);
                }
            }
            StmtKind::Expr(expr) => self.walk_expr(expr),
            StmtKind::ForRange(for_range) => {
                self.walk_expr(&for_range.start);
                self.walk_expr(&for_range.end);
                self.walk_block(&for_range.body);
            }
            StmtKind::ForC(for_c) => {
                self.walk_stmt(&for_c.init);
                self.walk_expr(&for_c.condition);
                self.walk_stmt(&for_c.step);
                self.walk_block(&for_c.body);
            }
            StmtKind::While { condition, body } => {
                self.walk_expr(condition);
                self.walk_block(body);
            }
            StmtKind::Loop(body) => self.walk_block(body),
        }
    }

    fn walk_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Identifier(name) => self.record(name),
            ExprKind::Binary { left, right, .. } => {
                self.walk_expr(left);
                self.walk_expr(right);
            }
            ExprKind::Unary { operand, .. } => self.walk_expr(operand),
            ExprKind::Call { callee, args } => {
                self.walk_expr(callee);
                for arg in args {
                    self.walk_expr(arg);
                }
            }
            ExprKind::Member { object, .. } => self.walk_expr(object),
            ExprKind::Index { object, index } => {
                self.walk_expr(object);
                self.walk_expr(index);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.walk_expr(element);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.walk_expr(element),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.walk_expr(&field.value);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.walk_expr(condition);
                self.walk_block(then_branch);
                if let Some(branch) = else_branch {
                    self.walk_expr(branch);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.walk_expr(scrutinee);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.walk_expr(guard);
                    }
                    self.walk_expr(&arm.body);
                }
            }
            ExprKind::Block(block) => self.walk_block(block),
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.walk_expr(start);
                }
                if let Some(end) = end {
                    self.walk_expr(end);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.walk_expr(target);
                self.walk_expr(value);
            }
            ExprKind::Return(Some(inner))
            | ExprKind::Sizeof(SizeofOperand::Expr(inner))
            | ExprKind::Alignof(SizeofOperand::Expr(inner))
            | ExprKind::Paren(inner) => self.walk_expr(inner),
            _ => {}
        }
    }

    fn record(&mut self, name: &str) {
        if !self.bound.contains(name) && self.seen_set.insert(name.to_owned()) {
            self.seen.push(name.to_owned());
        }
    }
}
