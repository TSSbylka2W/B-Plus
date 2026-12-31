use crate::neuro_agent_ir::{IrExpr, IrFunction, IrLoop, IrStmt};
use crate::neuro_agent_ir_program_util::{
    assign, bin, guard, if_stmt, int, let_stmt, return_stmt, var, var_stmt, while_stmt,
};

fn mask_byte() -> IrExpr {
    bin("-", bin("*", int(16), int(16)), int(1))
}

fn popcount_function() -> IrFunction {
    let x = "x";
    let count = "count";
    let stmts = vec![
        var_stmt(x, bin("&", var("value"), mask_byte())),
        var_stmt(count, int(0)),
        while_stmt(
            bin(">", var(x), int(0)),
            vec![
                assign(
                    count,
                    bin("+", var(count), bin("&", var(x), int(1))),
                ),
                assign(
                    x,
                    bin("&", bin(">>", var(x), int(1)), mask_byte()),
                ),
            ],
        ),
        return_stmt(var(count)),
    ];
    IrFunction {
        name: "popcount".to_owned(),
        params: vec![("value".to_owned(), "i64".to_owned())],
        return_type: "i64".to_owned(),
        stmts,
    }
}

fn select_bit_function() -> IrFunction {
    let rest = "rest";
    let index = "index";
    let seen = "seen";
    let low = "low";
    let body = vec![
        let_stmt(low, bin("&", var(rest), int(1))),
        if_stmt(
            bin(">", var(low), int(0)),
            vec![
                guard(
                    bin("==", var(seen), var("nth")),
                    var(index),
                ),
                assign(seen, bin("+", var(seen), int(1))),
            ],
        ),
        assign(
            rest,
            bin("&", bin(">>", var(rest), int(1)), mask_byte()),
        ),
        assign(index, bin("+", var(index), int(1))),
    ];
    let stmts = vec![
        guard(
            bin(
                "||",
                bin("<", var("byte"), int(0)),
                bin("<", var("nth"), int(0)),
            ),
            int(-1),
        ),
        var_stmt(rest, bin("&", var("byte"), mask_byte())),
        var_stmt(index, int(0)),
        var_stmt(seen, int(0)),
        while_stmt(
            bin(
                "&&",
                bin(">", var(rest), int(0)),
                bin("<", var(index), int(8)),
            ),
            body,
        ),
        return_stmt(int(-1)),
    ];
    IrFunction {
        name: "select_bit".to_owned(),
        params: vec![
            ("byte".to_owned(), "i64".to_owned()),
            ("nth".to_owned(), "i64".to_owned()),
        ],
        return_type: "i64".to_owned(),
        stmts,
    }
}

fn mod_inverse_function() -> IrFunction {
    let old_r = "old_r";
    let current_r = "current_r";
    let old_s = "old_s";
    let current_s = "current_s";
    let steps = "steps";
    let quotient = "quotient";
    let next_r = "next_r";
    let next_s = "next_s";
    let limit = bin("*", int(16), int(16));
    let loop_body = vec![
        guard(bin("<=", var(current_r), int(0)), int(-1)),
        let_stmt(quotient, bin("/", var(old_r), var(current_r))),
        let_stmt(
            next_r,
            bin("-", var(old_r), bin("*", var(quotient), var(current_r))),
        ),
        assign(old_r, var(current_r)),
        assign(current_r, var(next_r)),
        let_stmt(
            next_s,
            bin("-", var(old_s), bin("*", var(quotient), var(current_s))),
        ),
        assign(old_s, var(current_s)),
        assign(current_s, var(next_s)),
        assign(steps, bin("+", var(steps), int(1))),
    ];
    let stmts = vec![
        guard(bin("<=", var("modulus"), int(1)), int(-1)),
        guard(bin("<", var("value"), int(0)), int(-1)),
        var_stmt(old_r, bin("%", var("value"), var("modulus"))),
        var_stmt(current_r, var("modulus")),
        var_stmt(old_s, int(1)),
        var_stmt(current_s, int(0)),
        var_stmt(steps, int(0)),
        while_stmt(
            bin(
                "&&",
                bin(">", var(current_r), int(0)),
                bin("<", var(steps), limit),
            ),
            loop_body,
        ),
        guard(bin(">", var(current_r), int(0)), int(-1)),
        guard(
            bin(
                "!=",
                bin("-", var(old_r), int(1)),
                int(0),
            ),
            int(-1),
        ),
        let_stmt("normalized", bin("%", var(old_s), var("modulus"))),
        guard(
            bin("<", var("normalized"), int(0)),
            bin("+", var("normalized"), var("modulus")),
        ),
        return_stmt(var("normalized")),
    ];
    IrFunction {
        name: "mod_inverse".to_owned(),
        params: vec![
            ("value".to_owned(), "i64".to_owned()),
            ("modulus".to_owned(), "i64".to_owned()),
        ],
        return_type: "i64".to_owned(),
        stmts,
    }
}

fn collect_expr_calls(expr: &IrExpr, out: &mut Vec<String>) {
    match expr {
        IrExpr::Call(name, args) => {
            out.push(name.clone());
            for arg in args {
                collect_expr_calls(arg, out);
            }
        }
        IrExpr::Unary(_, inner) | IrExpr::Field(inner, _) | IrExpr::Cast(inner, _) => {
            collect_expr_calls(inner, out);
        }
        IrExpr::Index(base, index) => {
            collect_expr_calls(base, out);
            collect_expr_calls(index, out);
        }
        IrExpr::Method(base, name, args) => {
            collect_expr_calls(base, out);
            out.push(name.clone());
            for arg in args {
                collect_expr_calls(arg, out);
            }
        }
        IrExpr::Binary(_, left, right) => {
            collect_expr_calls(left, out);
            collect_expr_calls(right, out);
        }
        IrExpr::Cond(cond, then_expr, else_expr) => {
            collect_expr_calls(cond, out);
            collect_expr_calls(then_expr, out);
            collect_expr_calls(else_expr, out);
        }
        IrExpr::Int(_) | IrExpr::Bool(_) | IrExpr::Var(_) => {}
    }
}

fn collect_stmt_calls(stmt: &IrStmt, out: &mut Vec<String>) {
    match stmt {
        IrStmt::Let { expr, .. }
        | IrStmt::Var { expr, .. }
        | IrStmt::Assign { expr, .. }
        | IrStmt::Expr(expr)
        | IrStmt::Return(expr) => collect_expr_calls(expr, out),
        IrStmt::Guard { cond, ret } => {
            collect_expr_calls(cond, out);
            collect_expr_calls(ret, out);
        }
        IrStmt::If { cond, body } | IrStmt::While { cond, body } => {
            collect_expr_calls(cond, out);
            for item in body {
                collect_stmt_calls(item, out);
            }
        }
        IrStmt::ForEach { iter, body, .. } => {
            collect_expr_calls(iter, out);
            for item in body {
                collect_stmt_calls(item, out);
            }
        }
        IrStmt::IndexAssign { index, expr, .. } => {
            collect_expr_calls(index, out);
            collect_expr_calls(expr, out);
        }
        IrStmt::Loop(IrLoop::Fold(spec) | IrLoop::Scan(spec)) => {
            for expr in crate::neuro_agent_ir_codegen_collection::collection_exprs(spec) {
                collect_expr_calls(expr, out);
            }
        }
        IrStmt::Loop(_) => {}
        IrStmt::WhileLen { body, .. } => {
            for item in body {
                collect_stmt_calls(item, out);
            }
        }
    }
}

pub fn helpers_for(stmts: &[IrStmt]) -> Vec<IrFunction> {
    let mut calls = Vec::new();
    for stmt in stmts {
        collect_stmt_calls(stmt, &mut calls);
    }
    let mut out = Vec::new();
    if calls.iter().any(|name| name == "popcount") {
        out.push(popcount_function());
    }
    if calls.iter().any(|name| name == "select_bit") {
        out.push(select_bit_function());
    }
    if calls.iter().any(|name| name == "mod_inverse") {
        out.push(mod_inverse_function());
    }
    out
}
