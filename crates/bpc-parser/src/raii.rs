use super::raii_escape::escapes;
use super::raii_expr::rewrite_stmt;
use crate::ast::{
    BinaryOp, Block, Expr, ExprKind, Item, ItemKind, LetKeyword, LetStmt, Literal, PipelineItem,
    Stmt, StmtKind, TestItem,
};
use bpc_diagnostics::ByteSpan;

#[derive(Clone)]
pub struct Cleanup {
    pub var: String,
    pub action: &'static str,
    pub nonzero: bool,
    pub arg: Option<Expr>,
}

pub fn insert(items: Vec<Item>) -> Vec<Item> {
    let mut counter = 0_usize;
    items
        .into_iter()
        .map(|mut item| {
            match &mut item.kind {
                ItemKind::Function(function) => manage_block(&mut function.body, &mut counter),
                ItemKind::Entry(entry) => manage_block(&mut entry.body, &mut counter),
                ItemKind::State(state) => manage_state(state, &mut counter),
                ItemKind::Pipeline(pipeline) => manage_pipeline(pipeline, &mut counter),
                _ => {}
            }
            item
        })
        .collect()
}

pub fn insert_tests(tests: Vec<TestItem>) -> Vec<TestItem> {
    let mut counter = 0_usize;
    tests
        .into_iter()
        .map(|mut test| {
            manage_block(&mut test.body, &mut counter);
            test
        })
        .collect()
}

pub fn gen_span(counter: &mut usize) -> ByteSpan {
    *counter = counter.saturating_add(1);
    let base = 0x8000_0000_u32.saturating_add(
        u32::try_from(*counter)
            .unwrap_or(u32::MAX)
            .saturating_mul(8),
    );
    ByteSpan::saturating_new(base, base.saturating_add(4))
}

fn manage_state(state: &mut crate::ast::StateItem, counter: &mut usize) {
    for member in &mut state.members {
        match member {
            crate::ast::StateMember::Entry(block) | crate::ast::StateMember::Exit(block) => {
                manage_block(block, counter);
            }
            crate::ast::StateMember::Transition(transition) => {
                if let Some(body) = &mut transition.body {
                    manage_block(body, counter);
                }
            }
            crate::ast::StateMember::Var(_) => {}
        }
    }
}

fn manage_pipeline(pipeline: &mut PipelineItem, counter: &mut usize) {
    for resource in &mut pipeline.resources {
        manage_statements(&mut resource.statements, counter);
    }
    for pass in &mut pipeline.passes {
        manage_statements(&mut pass.statements, counter);
    }
}

pub fn manage_block(block: &mut Block, counter: &mut usize) {
    manage_statements(&mut block.statements, counter);
}

fn manage_statements(statements: &mut Vec<Stmt>, counter: &mut usize) {
    for statement in statements.iter_mut() {
        super::raii_nested::manage_nested_stmt(statement, counter);
    }
    let mut cleanups = Vec::new();
    for statement in statements.iter() {
        if let Some(cleanup) = resource_of(statement)
            && !escapes(statements, &cleanup.var, cleanup.action)
        {
            cleanups.push(cleanup);
        }
    }
    if cleanups.is_empty() {
        return;
    }
    cleanups.reverse();
    let managed: std::collections::BTreeSet<String> =
        cleanups.iter().map(|cleanup| cleanup.var.clone()).collect();
    let mut active: Vec<Cleanup> = Vec::new();
    let mut rewritten = Vec::with_capacity(statements.len());
    for mut statement in std::mem::take(statements) {
        if let Some(cleanup) = resource_of(&statement)
            && managed.contains(&cleanup.var)
        {
            if cleanup.action == "mutex_unlock"
                && let Some(target) = cleanup.arg.as_ref()
            {
                statement = super::raii_lock::acquire_statement(target, counter);
            }
            active.insert(0, cleanup);
        }
        rewrite_stmt(&mut statement, &active, counter, true);
        rewritten.push(statement);
    }
    let diverges = rewritten.last().is_some_and(statement_diverges);
    if !diverges {
        for cleanup in &active {
            rewritten.extend(cleanup_statements(cleanup, counter));
        }
    }
    *statements = rewritten;
}

fn resource_of(statement: &Stmt) -> Option<Cleanup> {
    let StmtKind::Let(let_stmt) = &statement.kind else {
        return None;
    };
    let init = let_stmt.init.as_ref()?;
    let ExprKind::Call { callee, args } = &init.kind else {
        return None;
    };
    let ExprKind::Identifier(name) = &callee.kind else {
        return None;
    };
    if name == "lock_guard" {
        return super::raii_lock::lock_cleanup(&let_stmt.name, args);
    }
    let (action, nonzero) = match name.as_str() {
        "file_open" => ("file_close", false),
        "mem_alloc" | "mem_alloc_zeroed" => ("mem_free", true),
        "thread_spawn" => ("thread_join", false),
        "net_tcp_listen"
        | "net_tcp_accept"
        | "net_tcp_connect"
        | "net_tcp_connect_timeout"
        | "net_udp_bind"
        | "net_iocp_create" => ("net_close", false),
        "raw_net_open" => ("raw_net_close", false),
        "io_uring_create" => ("io_uring_close", false),
        _ => return None,
    };
    Some(Cleanup {
        var: let_stmt.name.clone(),
        action,
        nonzero,
        arg: None,
    })
}

pub fn cleanup_statements(cleanup: &Cleanup, counter: &mut usize) -> Vec<Stmt> {
    if cleanup.action == "mutex_unlock" {
        return super::raii_lock::unlock_statement(cleanup, counter);
    }
    let let_span = gen_span(counter);
    let result = format!("__bplus_raii_result_{}", *counter);
    let var_span = gen_span(counter);
    let var = Expr::new(ExprKind::Identifier(cleanup.var.clone()), var_span);
    let guard_zero_span = gen_span(counter);
    let guard_zero = Expr::new(
        ExprKind::Literal(Literal::Int("0".to_owned())),
        guard_zero_span,
    );
    let guard_op = if cleanup.nonzero {
        BinaryOp::NotEqual
    } else {
        BinaryOp::GreaterEqual
    };
    let guard_span = gen_span(counter);
    let guard = Expr::new(
        ExprKind::Binary {
            op: guard_op,
            left: Box::new(var.clone()),
            right: Box::new(guard_zero),
        },
        guard_span,
    );
    let callee_span = gen_span(counter);
    let callee = Expr::new(ExprKind::Identifier(cleanup.action.to_owned()), callee_span);
    let call_span = gen_span(counter);
    let call = Expr::new(
        ExprKind::Call {
            callee: Box::new(callee),
            args: vec![var],
        },
        call_span,
    );
    let let_stmt = Stmt::new(
        StmtKind::Let(LetStmt {
            keyword: LetKeyword::Let,
            keyword_span: gen_span(counter),
            mutable: false,
            name: result.clone(),
            ty: None,
            init: Some(call),
        }),
        let_span,
    );
    let result_span = gen_span(counter);
    let result_expr = Expr::new(ExprKind::Identifier(result), result_span);
    let zero_span = gen_span(counter);
    let zero = Expr::new(ExprKind::Literal(Literal::Int("0".to_owned())), zero_span);
    let op = if cleanup.nonzero {
        BinaryOp::NotEqual
    } else {
        BinaryOp::Less
    };
    let condition_span = gen_span(counter);
    let condition = Expr::new(
        ExprKind::Binary {
            op,
            left: Box::new(result_expr),
            right: Box::new(zero),
        },
        condition_span,
    );
    let check_span = gen_span(counter);
    let empty_span = gen_span(counter);
    let check = Expr::new(
        ExprKind::If {
            condition: Box::new(condition),
            then_branch: Block {
                statements: Vec::new(),
                span: empty_span,
            },
            else_branch: None,
        },
        check_span,
    );
    let check_stmt = Stmt::new(StmtKind::Expr(check), gen_span(counter));
    let block_span = gen_span(counter);
    let outer_span = gen_span(counter);
    let outer = Expr::new(
        ExprKind::If {
            condition: Box::new(guard),
            then_branch: Block {
                statements: vec![let_stmt, check_stmt],
                span: block_span,
            },
            else_branch: None,
        },
        outer_span,
    );
    vec![Stmt::new(StmtKind::Expr(outer), gen_span(counter))]
}

fn statement_diverges(statement: &Stmt) -> bool {
    let StmtKind::Expr(expr) = &statement.kind else {
        return false;
    };
    expr_diverges(expr)
}

fn expr_diverges(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Return(_) | ExprKind::Break | ExprKind::Continue => true,
        ExprKind::Paren(inner) | ExprKind::Try(inner) => expr_diverges(inner),
        ExprKind::Block(block) => block.statements.last().is_some_and(statement_diverges),
        ExprKind::If {
            then_branch,
            else_branch: Some(else_branch),
            ..
        } => {
            then_branch
                .statements
                .last()
                .is_some_and(statement_diverges)
                && expr_diverges(else_branch)
        }
        ExprKind::Match { arms, .. } => {
            !arms.is_empty() && arms.iter().all(|arm| expr_diverges(&arm.body))
        }
        _ => false,
    }
}
