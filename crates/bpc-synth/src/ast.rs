use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal, TypeExpr, UnaryOp};
use bpc_parser::parse_program;

#[must_use]
pub fn span() -> ByteSpan {
    ByteSpan::saturating_new(0, 0)
}

#[must_use]
pub fn ident(name: &str) -> Expr {
    Expr::new(ExprKind::Identifier(name.to_owned()), span())
}

#[must_use]
pub fn integer(value: i64) -> Expr {
    Expr::new(ExprKind::Literal(Literal::Int(value.to_string())), span())
}

#[must_use]
pub fn binary(op: BinaryOp, left: Expr, right: Expr) -> Expr {
    Expr::new(
        ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        span(),
    )
}

#[must_use]
pub fn unary(op: UnaryOp, operand: Expr) -> Expr {
    Expr::new(
        ExprKind::Unary {
            op,
            operand: Box::new(operand),
        },
        span(),
    )
}

#[must_use]
pub fn call(callee: Expr, args: Vec<Expr>) -> Expr {
    Expr::new(
        ExprKind::Call {
            callee: Box::new(callee),
            args,
        },
        span(),
    )
}

#[must_use]
pub fn strip(expr: &Expr) -> &Expr {
    let mut current = expr;
    while let ExprKind::Paren(inner) = &current.kind {
        current = inner;
    }
    current
}

#[must_use]
pub fn render_expr(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Literal(Literal::Int(text) | Literal::Float(text)) => text.clone(),
        ExprKind::Literal(Literal::Bool(value)) => value.to_string(),
        ExprKind::Literal(Literal::String(text)) => format!("\"{text}\""),
        ExprKind::Literal(Literal::Char(text)) => format!("'{text}'"),
        ExprKind::Literal(Literal::Byte(text)) => format!("b'{text}'"),
        ExprKind::Literal(Literal::ByteString(text)) => format!("b\"{text}\""),
        ExprKind::Literal(Literal::Null) => "null".to_owned(),
        ExprKind::Identifier(name) => name.clone(),
        ExprKind::Binary { op, left, right } => format!(
            "({} {} {})",
            render_expr(left),
            op_text(*op),
            render_expr(right)
        ),
        ExprKind::Unary { op, operand } => {
            format!("({}{})", unary_text(*op), render_expr(operand))
        }
        ExprKind::Call { callee, args } => {
            let rendered: Vec<String> = args.iter().map(render_expr).collect();
            format!("{}({})", render_expr(callee), rendered.join(", "))
        }
        ExprKind::Member { object, name } => format!("{}.{name}", render_expr(object)),
        ExprKind::Index { object, index } => {
            format!("{}[{}]", render_expr(object), render_expr(index))
        }
        ExprKind::Paren(inner) => render_expr(inner),
        ExprKind::Cast { operand, target } => {
            format!("{} as {}", render_expr(operand), render_type(target))
        }
        ExprKind::Array(items) => {
            let rendered: Vec<String> = items.iter().map(render_expr).collect();
            format!("[{}]", rendered.join(", "))
        }
        ExprKind::ArrayRepeat { element, count } => {
            format!("[{}; {count}]", render_expr(element))
        }
        ExprKind::Range {
            start,
            end,
            inclusive,
        } => {
            let left = start
                .as_ref()
                .map_or_else(String::new, |item| render_expr(item));
            let right = end
                .as_ref()
                .map_or_else(String::new, |item| render_expr(item));
            format!("{left}{}{right}", if *inclusive { "..=" } else { ".." })
        }
        ExprKind::Return(value) => value.as_ref().map_or_else(
            || "return".to_owned(),
            |item| format!("return {}", render_expr(item)),
        ),
        ExprKind::Break => "break".to_owned(),
        ExprKind::Continue => "continue".to_owned(),
        ExprKind::Try(inner) => format!("{}?", render_expr(inner)),
        _ => String::new(),
    }
}

#[must_use]
pub fn render_type(ty: &TypeExpr) -> String {
    ty.render()
}

fn op_text(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Subtract => "-",
        BinaryOp::Multiply => "*",
        BinaryOp::Divide => "/",
        BinaryOp::Remainder => "%",
        BinaryOp::BitAnd => "&",
        BinaryOp::BitOr => "|",
        BinaryOp::BitXor => "^",
        BinaryOp::ShiftLeft => "<<",
        BinaryOp::ShiftRight => ">>",
        BinaryOp::Equal => "==",
        BinaryOp::NotEqual => "!=",
        BinaryOp::Less => "<",
        BinaryOp::LessEqual => "<=",
        BinaryOp::Greater => ">",
        BinaryOp::GreaterEqual => ">=",
        BinaryOp::LogicalAnd => "&&",
        BinaryOp::LogicalOr => "||",
    }
}

fn unary_text(op: UnaryOp) -> &'static str {
    match op {
        UnaryOp::Negate => "-",
        UnaryOp::Not => "!",
        UnaryOp::BitNot => "~",
        UnaryOp::Reference => "&",
        UnaryOp::MutableReference => "&mut ",
        UnaryOp::Dereference => "*",
    }
}

pub fn parse_expr_text(text: &str) -> Option<Expr> {
    let source = format!("fn __synth_probe(x: i64) -> i64 ensures({text}) {{ return x }}");
    let program = parse_program(&source, "synth-probe.bplus").ok()?;
    let item = program.items().first()?;
    let bpc_parser::ast::ItemKind::Function(function) = &item.kind else {
        return None;
    };
    let clause = function.clauses.first()?;
    Some(clause.expr.clone())
}
