use super::extended::walk;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr, ExprKind, FunctionItem, Program, Stmt, StmtKind, UnaryOp};
use std::collections::BTreeSet;

fn strip(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Paren(inner) | ExprKind::Try(inner) => strip(inner),
        _ => expr,
    }
}

fn root_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name),
        ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => root_name(object),
        ExprKind::Paren(inner) | ExprKind::Try(inner) => root_name(inner),
        ExprKind::Unary {
            op: UnaryOp::Dereference,
            operand,
        } => root_name(operand),
        _ => None,
    }
}

fn contains_name(expr: &Expr, name: &str) -> bool {
    let mut found = false;
    walk::visit_expr(expr, &mut |inner| {
        if matches!(&inner.kind, ExprKind::Identifier(identifier) if identifier == name) {
            found = true;
        }
    });
    found
}

fn is_read_builtin(name: &str) -> bool {
    matches!(
        name,
        "mem_read_u8"
            | "mem_read_i64"
            | "mem_const_eq"
            | "strlen"
            | "strcmp"
            | "str_concat"
            | "mem_eq_secret"
            | "secret_eq_ct"
            | "mem_find_pattern"
            | "mem_checksum32"
            | "mem_find_header_end"
            | "print_i64"
            | "print_bool"
            | "print_f64"
            | "print_i32"
            | "print_u64"
            | "print"
            | "atomic_load"
            | "futex_wait"
            | "futex_wake"
            | "file_write"
            | "net_send"
            | "net_udp_send_to"
            | "io_uring_send"
            | "net_iocp_send"
            | "af_xdp_send"
            | "rio_send"
            | "available_parallelism"
    )
}

fn write_argument(name: &str, positions: &[usize]) -> bool {
    match name {
        "mem_copy" | "mem_set" | "mem_write_u8" | "mem_write_i64" | "mem_free"
        | "mem_free_secret" | "mem_mark_secret" | "atomic_store" | "atomic_add" | "atomic_cas"
        | "mutex_lock" | "mutex_unlock" => positions.contains(&0),
        "file_read" | "net_recv" | "net_udp_recv_from" | "net_iocp_recv" | "af_xdp_recv"
        | "rio_recv" => positions.contains(&1),
        "io_uring_recv" => positions.contains(&2),
        _ => false,
    }
}

fn call_mutates_shared(name: &str, args: &[Expr], shared: &str, pure: bool) -> bool {
    let positions: Vec<usize> = args
        .iter()
        .enumerate()
        .filter(|(_, arg)| contains_name(arg, shared))
        .map(|(index, _)| index)
        .collect();
    if positions.is_empty() || is_read_builtin(name) {
        return false;
    }
    write_argument(name, &positions) || !pure
}

fn callee_name(expr: &Expr) -> Option<&str> {
    match &strip(expr).kind {
        ExprKind::Identifier(name) => Some(name),
        _ => None,
    }
}

fn function_by_name<'a>(program: &'a Program, name: &str) -> Option<&'a FunctionItem> {
    program.items().iter().find_map(|item| match &item.kind {
        bpc_parser::ast::ItemKind::Function(function) if function.name == name => Some(function),
        _ => None,
    })
}

struct StepScan<'a> {
    shared: &'a str,
    globals: &'a BTreeSet<String>,
    program: &'a Program,
    violation: Option<ByteSpan>,
}

impl StepScan<'_> {
    fn flag(&mut self, span: ByteSpan) {
        if self.violation.is_none() {
            self.violation = Some(span);
        }
    }

    fn visit(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Assign { target, .. } => {
                if let Some(root) = root_name(target)
                    && (root == self.shared || self.globals.contains(root))
                {
                    self.flag(expr.span);
                }
            }
            ExprKind::Unary {
                op: UnaryOp::MutableReference,
                operand,
            } => {
                if contains_name(operand, self.shared) {
                    self.flag(expr.span);
                }
            }
            ExprKind::Call { callee, args } => {
                if let Some(name) = callee_name(callee) {
                    let pure = function_by_name(self.program, name).is_some_and(|function| {
                        function
                            .attributes
                            .iter()
                            .any(|attribute| attribute.name == "pure")
                    });
                    if call_mutates_shared(name, args, self.shared, pure) {
                        self.flag(expr.span);
                    }
                }
            }
            _ => {}
        }
    }
}

fn visit_stmt(scan: &mut StepScan<'_>, statement: &Stmt) {
    match &statement.kind {
        StmtKind::Let(binding) => {
            if let Some(init) = &binding.init {
                walk::visit_expr(init, &mut |expr| scan.visit(expr));
            }
        }
        StmtKind::Expr(expr) => walk::visit_expr(expr, &mut |inner| scan.visit(inner)),
        StmtKind::ForRange(for_range) => {
            walk::visit_expr(&for_range.start, &mut |expr| scan.visit(expr));
            walk::visit_expr(&for_range.end, &mut |expr| scan.visit(expr));
            visit_block(scan, &for_range.body);
        }
        StmtKind::ForC(for_c) => {
            visit_stmt(scan, &for_c.init);
            walk::visit_expr(&for_c.condition, &mut |expr| scan.visit(expr));
            visit_stmt(scan, &for_c.step);
            visit_block(scan, &for_c.body);
        }
        StmtKind::While { condition, body } => {
            walk::visit_expr(condition, &mut |expr| scan.visit(expr));
            visit_block(scan, body);
        }
        StmtKind::Loop(body) => visit_block(scan, body),
    }
}

fn visit_block(scan: &mut StepScan<'_>, block: &Block) {
    for statement in &block.statements {
        visit_stmt(scan, statement);
    }
}

pub(super) fn step_violation(
    function: &FunctionItem,
    shared: &str,
    globals: &BTreeSet<String>,
    program: &Program,
) -> Option<ByteSpan> {
    let mut scan = StepScan {
        shared,
        globals,
        program,
        violation: None,
    };
    visit_block(&mut scan, &function.body);
    scan.violation
}
