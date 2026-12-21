use bpc_parser::ast::{
    Block, Expr, ExprKind, ForCStmt, ForRangeStmt, MatchArm, SizeofOperand, Stmt, StmtKind,
};

pub(super) fn scan_last_uses(block: &Block) -> std::collections::HashMap<String, u32> {
    let mut last_use = std::collections::HashMap::new();
    walk_block(block, &mut last_use, None);
    last_use
}

fn update(last_use: &mut std::collections::HashMap<String, u32>, name: &str, end: u32) {
    let entry = last_use.entry(name.to_owned()).or_insert(0);
    if end > *entry {
        *entry = end;
    }
}

fn walk_block(
    block: &Block,
    last_use: &mut std::collections::HashMap<String, u32>,
    override_end: Option<u32>,
) {
    for statement in &block.statements {
        walk_stmt(statement, last_use, override_end);
    }
}

fn walk_stmt(
    statement: &Stmt,
    last_use: &mut std::collections::HashMap<String, u32>,
    override_end: Option<u32>,
) {
    let end = override_end.unwrap_or_else(|| statement.span.end());
    match &statement.kind {
        StmtKind::Let(let_stmt) => {
            if let Some(init) = &let_stmt.init {
                walk_expr(init, last_use, end);
            }
        }
        StmtKind::Expr(expr) => walk_expr(expr, last_use, end),
        StmtKind::ForRange(for_range) => walk_for_range(for_range, last_use, end),
        StmtKind::ForC(for_c) => walk_for_c(for_c, last_use, end),
        StmtKind::While { condition, body } => {
            walk_expr(condition, last_use, end);
            walk_block(body, last_use, Some(end));
        }
        StmtKind::Loop(body) => walk_block(body, last_use, Some(end)),
    }
}

fn walk_for_range(
    for_range: &ForRangeStmt,
    last_use: &mut std::collections::HashMap<String, u32>,
    end: u32,
) {
    walk_expr(&for_range.start, last_use, end);
    walk_expr(&for_range.end, last_use, end);
    walk_block(&for_range.body, last_use, Some(end));
}

fn walk_for_c(for_c: &ForCStmt, last_use: &mut std::collections::HashMap<String, u32>, end: u32) {
    walk_stmt(&for_c.init, last_use, Some(end));
    walk_expr(&for_c.condition, last_use, end);
    walk_stmt(&for_c.step, last_use, Some(end));
    walk_block(&for_c.body, last_use, Some(end));
}

fn walk_arms(arms: &[MatchArm], last_use: &mut std::collections::HashMap<String, u32>, end: u32) {
    for arm in arms {
        if let Some(guard) = &arm.guard {
            walk_expr(guard, last_use, end);
        }
        walk_expr(&arm.body, last_use, end);
    }
}

fn walk_expr(expr: &Expr, last_use: &mut std::collections::HashMap<String, u32>, end: u32) {
    match &expr.kind {
        ExprKind::Literal(_) | ExprKind::Break | ExprKind::Continue => {}
        ExprKind::Identifier(name) => update(last_use, name, end),
        ExprKind::Binary { left, right, .. } => {
            walk_expr(left, last_use, end);
            walk_expr(right, last_use, end);
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Member {
            object: operand, ..
        }
        | ExprKind::Cast { operand, .. } => walk_expr(operand, last_use, end),
        ExprKind::Call { callee, args } => {
            walk_expr(callee, last_use, end);
            for arg in args {
                walk_expr(arg, last_use, end);
            }
        }
        ExprKind::Index { object, index } => {
            walk_expr(object, last_use, end);
            walk_expr(index, last_use, end);
        }
        ExprKind::Array(elements) => {
            for element in elements {
                walk_expr(element, last_use, end);
            }
        }
        ExprKind::ArrayRepeat { element, .. } => walk_expr(element, last_use, end),
        ExprKind::StructLiteral { fields, .. } => {
            for field in fields {
                walk_expr(&field.value, last_use, end);
            }
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            walk_expr(condition, last_use, end);
            walk_block(then_branch, last_use, None);
            if let Some(branch) = else_branch {
                walk_expr(branch, last_use, end);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            walk_expr(scrutinee, last_use, end);
            walk_arms(arms, last_use, end);
        }
        ExprKind::Block(block) => walk_block(block, last_use, None),
        ExprKind::Range {
            start, end: stop, ..
        } => {
            if let Some(start) = start {
                walk_expr(start, last_use, end);
            }
            if let Some(stop) = stop {
                walk_expr(stop, last_use, end);
            }
        }
        ExprKind::Assign { target, value, .. } => {
            walk_expr(target, last_use, end);
            walk_expr(value, last_use, end);
        }
        ExprKind::Return(value) => {
            if let Some(value) = value {
                walk_expr(value, last_use, end);
            }
        }
        ExprKind::Try(inner) | ExprKind::Paren(inner) => walk_expr(inner, last_use, end),
        ExprKind::Sizeof(operand) | ExprKind::Alignof(operand) => {
            if let SizeofOperand::Expr(inner) = operand {
                walk_expr(inner, last_use, end);
            }
        }
    }
}
