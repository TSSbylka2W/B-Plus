use super::{Context, attribute_present, type_is_result_like};
use bpc_parser::ast::{Block, Expr, ExprKind, ItemKind, StateMember, Stmt, StmtKind};

use bpc_resolver::DefKind;

const MUST_USE_BUILTINS: &[&str] = &[
    "mem_alloc",
    "mem_alloc_zeroed",
    "__bpc_arena_alloc",
    "file_open",
    "file_read",
    "file_write",
    "file_close",
    "file_size",
    "file_exists",
    "file_remove",
    "file_list",
    "file_make_dir",
    "read_file",
    "write_file",
    "append_file",
    "mmap_open",
    "net_tcp_listen",
    "net_tcp_accept",
    "net_tcp_connect",
    "net_tcp_connect_timeout",
    "raw_net_open",
    "raw_net_recv",
    "raw_net_send",
    "raw_net_close",
    "af_xdp_open",
    "af_xdp_recv",
    "af_xdp_send",
    "af_xdp_close",
    "rio_open",
    "rio_recv",
    "rio_send",
    "rio_wait",
    "rio_close",
    "csprng_fill",
    "taint_slice_checked",
    "nonce_consume",
    "mem_find_pattern",
    "str_find_byte",
    "pin_current_thread",
    "net_udp_bind",
    "net_local_port",
    "net_send",
    "net_recv",
    "net_udp_send_to",
    "net_udp_recv_from",
    "net_close",
    "io_uring_create",
    "io_uring_recv",
    "io_uring_send",
    "io_uring_wait",
    "io_uring_close",
    "thread_spawn",
    "proc_exec_capture",
    "dll_open",
    "dll_sym",
];

struct Checker<'a, 'b> {
    ctx: &'a Context<'b>,
    out: &'a mut Vec<bpc_diagnostics::Diagnostic>,
}

pub(super) fn check_program(ctx: &Context<'_>, out: &mut Vec<bpc_diagnostics::Diagnostic>) {
    let mut checker = Checker { ctx, out };
    for item in ctx.program.items() {
        match &item.kind {
            ItemKind::Function(function) => checker.check_block(&function.body),
            ItemKind::Entry(entry) => checker.check_block(&entry.body),
            ItemKind::Global(statement) => checker.check_stmt(statement),
            ItemKind::State(state) => {
                for member in &state.members {
                    match member {
                        StateMember::Var(statement) => checker.check_stmt(statement),
                        StateMember::Entry(block) | StateMember::Exit(block) => {
                            checker.check_block(block);
                        }
                        StateMember::Transition(transition) => {
                            if let Some(guard) = &transition.guard {
                                checker.check_expr(guard);
                            }
                            if let Some(body) = &transition.body {
                                checker.check_block(body);
                            }
                        }
                    }
                }
            }
            ItemKind::Pipeline(pipeline) => {
                for resource in &pipeline.resources {
                    for statement in &resource.statements {
                        checker.check_stmt(statement);
                    }
                }
                for pass in &pipeline.passes {
                    for statement in &pass.statements {
                        checker.check_stmt(statement);
                    }
                }
            }
            ItemKind::Fire(fire) => {
                for arg in &fire.args {
                    checker.check_expr(arg);
                }
            }
            ItemKind::Struct(_)
            | ItemKind::Enum(_)
            | ItemKind::Import(_)
            | ItemKind::Trait(_)
            | ItemKind::Impl(_) => {}
        }
    }
}

impl Checker<'_, '_> {
    fn check_block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.check_stmt(statement);
        }
    }

    fn check_stmt(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let(let_stmt) => {
                if let Some(init) = &let_stmt.init {
                    self.check_expr(init);
                }
            }
            StmtKind::Expr(expr) => {
                self.check_ignored(expr);
                self.check_expr(expr);
            }
            StmtKind::ForRange(for_range) => {
                self.check_expr(&for_range.start);
                self.check_expr(&for_range.end);
                self.check_block(&for_range.body);
            }
            StmtKind::ForC(for_c) => {
                self.check_stmt(&for_c.init);
                self.check_expr(&for_c.condition);
                self.check_stmt(&for_c.step);
                self.check_block(&for_c.body);
            }
            StmtKind::While { condition, body } => {
                self.check_expr(condition);
                self.check_block(body);
            }
            StmtKind::Loop(body) => self.check_block(body),
        }
    }

    fn check_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.check_expr(condition);
                self.check_block(then_branch);
                if let Some(branch) = else_branch {
                    self.check_expr(branch);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.check_expr(scrutinee);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.check_expr(guard);
                    }
                    self.check_expr(&arm.body);
                }
            }
            ExprKind::Block(block) => self.check_block(block),
            ExprKind::Binary { left, right, .. } => {
                self.check_expr(left);
                self.check_expr(right);
            }
            ExprKind::Unary { operand, .. } | ExprKind::Try(operand) | ExprKind::Paren(operand) => {
                self.check_expr(operand);
            }
            ExprKind::Call { callee, args } => {
                self.check_expr(callee);
                for arg in args {
                    self.check_expr(arg);
                }
            }
            ExprKind::Member { object, .. } => self.check_expr(object),
            ExprKind::Index { object, index } => {
                self.check_expr(object);
                self.check_expr(index);
            }
            ExprKind::Array(elements) => {
                for element in elements {
                    self.check_expr(element);
                }
            }
            ExprKind::ArrayRepeat { element, .. } => self.check_expr(element),
            ExprKind::StructLiteral { fields, .. } => {
                for field in fields {
                    self.check_expr(&field.value);
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(start) = start {
                    self.check_expr(start);
                }
                if let Some(end) = end {
                    self.check_expr(end);
                }
            }
            ExprKind::Assign { target, value, .. } => {
                self.check_expr(target);
                self.check_expr(value);
            }
            ExprKind::Return(Some(value)) => self.check_expr(value),
            ExprKind::Cast { operand, .. } => self.check_expr(operand),
            _ => {}
        }
    }

    fn check_ignored(&mut self, expr: &Expr) {
        let ExprKind::Call { callee, .. } = &expr.kind else {
            return;
        };
        let Some(message) = self.must_use_reason(expr, callee) else {
            return;
        };
        self.ctx.report(
            self.out,
            "E0514",
            message,
            expr.span,
            "bind the result, check it, or explicitly consume it",
        );
    }

    fn must_use_reason(&self, expr: &Expr, callee: &Expr) -> Option<String> {
        if let Some((id, DefKind::Function)) = self.ctx.call_target(callee)
            && let Some(function) = self.ctx.function_by_id(id)
        {
            if attribute_present(&function.attributes, "must_use") {
                return Some(format!(
                    "return value of `#[must_use]` function `{}` is ignored",
                    function.name
                ));
            }
            let rendered = function.return_type.render();
            let base = rendered
                .split_once('<')
                .map_or(rendered.as_str(), |(base, _)| base);
            let base = base.split_once("__").map_or(base, |(base, _)| base);
            if matches!(base, "Result" | "Option") {
                return Some(format!(
                    "Result/Option returned by `{}` is ignored (must be used)",
                    function.name
                ));
            }
        }
        if let Some(name) = builtin_callee_name(callee)
            && MUST_USE_BUILTINS.contains(&name.as_str())
        {
            return Some(format!(
                "return value of `{name}` is ignored (must be used)"
            ));
        }
        if type_is_result_like(&self.ctx.expr_ty(expr), self.ctx.resolution) {
            return Some("Result/Option value is ignored (must be used)".to_owned());
        }
        None
    }
}

fn builtin_callee_name(callee: &Expr) -> Option<String> {
    match &callee.kind {
        ExprKind::Identifier(name) | ExprKind::Member { name, .. } => Some(name.clone()),
        _ => None,
    }
}
