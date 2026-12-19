use bpc_parser::ast::{Block, Expr, ExprKind, ItemKind, Program, SizeofOperand, Stmt, StmtKind};

pub(super) fn thread_writes_param(callee: &Expr, program: &Program) -> bool {
    let ExprKind::Identifier(name) = &callee.kind else {
        return true;
    };
    let Some(function) = program.items().iter().find_map(|item| match &item.kind {
        ItemKind::Function(function) if &function.name == name => Some(function),
        _ => None,
    }) else {
        return true;
    };
    let Some(param) = function.params.first() else {
        return false;
    };
    let mut scan = ParamWriteScan {
        param: &param.name,
        writes: false,
    };
    scan.block(&function.body);
    scan.writes
}

struct ParamWriteScan<'a> {
    param: &'a str,
    writes: bool,
}

impl ParamWriteScan<'_> {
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
            StmtKind::ForRange(range) => {
                self.expr(&range.start);
                self.expr(&range.end);
                self.block(&range.body);
            }
            StmtKind::ForC(for_c) => {
                self.stmt(&for_c.init);
                self.expr(&for_c.condition);
                self.stmt(&for_c.step);
                self.block(&for_c.body);
            }
            StmtKind::While { condition, body } => {
                self.expr(condition);
                self.block(body);
            }
            StmtKind::Loop(body) => self.block(body),
        }
    }

    fn expr(&mut self, expr: &Expr) {
        if self.writes {
            return;
        }
        match &expr.kind {
            ExprKind::Assign { target, value, .. } => {
                if self.contains_param(target) {
                    self.writes = true;
                }
                self.expr(target);
                self.expr(value);
            }
            ExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::Unary { operand, .. } => self.expr(operand),
            ExprKind::Call { callee, args } => {
                if let ExprKind::Identifier(name) = &callee.kind
                    && is_mutating_builtin(name)
                    && args.iter().any(|arg| self.contains_param(arg))
                {
                    self.writes = true;
                }
                self.expr(callee);
                for arg in args {
                    self.expr(arg);
                }
            }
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
            ExprKind::Return(Some(value)) => self.expr(value),
            ExprKind::Try(inner)
            | ExprKind::Paren(inner)
            | ExprKind::Cast { operand: inner, .. }
            | ExprKind::Sizeof(SizeofOperand::Expr(inner))
            | ExprKind::Alignof(SizeofOperand::Expr(inner)) => self.expr(inner),
            _ => {}
        }
    }

    fn contains_param(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Identifier(name) => name == self.param,
            ExprKind::Paren(inner)
            | ExprKind::Try(inner)
            | ExprKind::Cast { operand: inner, .. } => self.contains_param(inner),
            ExprKind::Unary { operand, .. } => self.contains_param(operand),
            ExprKind::Member { object, .. } => self.contains_param(object),
            ExprKind::Index { object, index } => {
                self.contains_param(object) || self.contains_param(index)
            }
            ExprKind::Binary { left, right, .. } => {
                self.contains_param(left) || self.contains_param(right)
            }
            _ => false,
        }
    }
}

fn is_mutating_builtin(name: &str) -> bool {
    matches!(
        name,
        "mem_set"
            | "mem_copy"
            | "mem_write_u8"
            | "mem_write_i64"
            | "file_read"
            | "net_recv"
            | "net_udp_recv_from"
            | "io_uring_recv"
            | "net_iocp_recv"
    )
}
