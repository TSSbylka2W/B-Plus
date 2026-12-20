use super::raii::{Cleanup, gen_span};
use crate::ast::{Expr, ExprKind, Stmt, StmtKind};

pub fn lock_cleanup(binding: &str, args: &[Expr]) -> Option<Cleanup> {
    if args.len() != 1 || !is_lock_target(&args[0]) {
        return None;
    }
    Some(Cleanup {
        var: binding.to_owned(),
        action: "mutex_unlock",
        nonzero: false,
        arg: Some(args[0].clone()),
    })
}

fn is_lock_target(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Identifier(_) => true,
        ExprKind::Member { object, .. } => is_lock_target(object),
        ExprKind::Paren(inner) => is_lock_target(inner),
        _ => false,
    }
}

pub fn acquire_statement(target: &Expr, counter: &mut usize) -> Stmt {
    let call = call("mutex_lock", target, counter);
    let span = call.span;
    Stmt::new(StmtKind::Expr(call), span)
}

pub fn unlock_statement(cleanup: &Cleanup, counter: &mut usize) -> Vec<Stmt> {
    let target = cleanup.arg.as_ref();
    let call = match target {
        Some(expr) => call("mutex_unlock", expr, counter),
        None => ident_call("mutex_unlock", &cleanup.var, counter),
    };
    let span = call.span;
    vec![Stmt::new(StmtKind::Expr(call), span)]
}

fn call(name: &str, target: &Expr, counter: &mut usize) -> Expr {
    let callee_span = gen_span(counter);
    let callee = Expr::new(ExprKind::Identifier(name.to_owned()), callee_span);
    let arg = respan(target, counter);
    let call_span = gen_span(counter);
    Expr::new(
        ExprKind::Call {
            callee: Box::new(callee),
            args: vec![arg],
        },
        call_span,
    )
}

fn ident_call(name: &str, target: &str, counter: &mut usize) -> Expr {
    let callee_span = gen_span(counter);
    let callee = Expr::new(ExprKind::Identifier(name.to_owned()), callee_span);
    let arg_span = gen_span(counter);
    let arg = Expr::new(ExprKind::Identifier(target.to_owned()), arg_span);
    let call_span = gen_span(counter);
    Expr::new(
        ExprKind::Call {
            callee: Box::new(callee),
            args: vec![arg],
        },
        call_span,
    )
}

fn respan(expr: &Expr, counter: &mut usize) -> Expr {
    let kind = match &expr.kind {
        ExprKind::Identifier(name) => ExprKind::Identifier(name.clone()),
        ExprKind::Member { object, name } => ExprKind::Member {
            object: Box::new(respan(object, counter)),
            name: name.clone(),
        },
        ExprKind::Paren(inner) => ExprKind::Paren(Box::new(respan(inner, counter))),
        other => other.clone(),
    };
    Expr::new(kind, gen_span(counter))
}
