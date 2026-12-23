use crate::ast::render_type;
use bpc_parser::ast::{
    AssignOp, BinaryOp, Block, Expr, ExprKind, LetKeyword, Literal, Pattern, SizeofOperand, Stmt,
    StmtKind, UnaryOp,
};

#[must_use]
pub fn render_expr(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Literal(literal) => render_literal(literal),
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
        } => render_range(start.as_deref(), end.as_deref(), *inclusive),
        ExprKind::Return(value) => value.as_ref().map_or_else(
            || "return".to_owned(),
            |item| format!("return {}", render_expr(item)),
        ),
        ExprKind::Break => "break".to_owned(),
        ExprKind::Continue => "continue".to_owned(),
        ExprKind::Try(inner) => format!("{}?", render_expr(inner)),
        ExprKind::Cast { operand, target } => {
            format!("{} as {}", render_expr(operand), render_type(target))
        }
        ExprKind::Paren(inner) => render_expr(inner),
        _ => render_compound(expr),
    }
}

fn render_compound(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::StructLiteral { name, fields } => {
            let rendered: Vec<String> = fields
                .iter()
                .map(|field| format!("{}: {}", field.name, render_expr(&field.value)))
                .collect();
            format!("{name} {{ {} }}", rendered.join(", "))
        }
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            let mut text = format!(
                "if {} {{ {} }}",
                render_expr(condition),
                render_block(then_branch)
            );
            if let Some(branch) = else_branch {
                text.push_str(" else ");
                text.push_str(&render_else(branch));
            }
            text
        }
        ExprKind::Match { scrutinee, arms } => {
            let rendered: Vec<String> =
                arms.iter()
                    .map(|arm| {
                        let guard = arm.guard.as_ref().map_or_else(String::new, |guard| {
                            format!(" if {}", render_expr(guard))
                        });
                        format!(
                            "{}{} => {}",
                            render_pattern(&arm.pattern),
                            guard,
                            render_expr(&arm.body)
                        )
                    })
                    .collect();
            format!(
                "match {} {{ {} }}",
                render_expr(scrutinee),
                rendered.join(", ")
            )
        }
        ExprKind::Block(block) => format!("{{ {} }}", render_block(block)),
        ExprKind::Assign { target, op, value } => format!(
            "{} {} {}",
            render_expr(target),
            assign_text(*op),
            render_expr(value)
        ),
        ExprKind::Sizeof(operand) => format!("sizeof({})", render_sizeof(operand)),
        ExprKind::Alignof(operand) => format!("alignof({})", render_sizeof(operand)),
        _ => String::new(),
    }
}

fn render_range(start: Option<&Expr>, end: Option<&Expr>, inclusive: bool) -> String {
    let left = start.map_or_else(String::new, render_expr);
    let right = end.map_or_else(String::new, render_expr);
    format!("{left}{}{right}", if inclusive { "..=" } else { ".." })
}

fn render_else(branch: &Expr) -> String {
    match &branch.kind {
        ExprKind::Block(block) => format!("{{ {} }}", render_block(block)),
        _ => render_expr(branch),
    }
}

fn render_block(block: &Block) -> String {
    block
        .statements
        .iter()
        .map(render_stmt)
        .collect::<Vec<String>>()
        .join(" ")
}

fn render_stmt(stmt: &Stmt) -> String {
    match &stmt.kind {
        StmtKind::Let(let_stmt) => render_let(let_stmt),
        StmtKind::Expr(expr) => format!("{};", render_expr(expr)),
        StmtKind::ForRange(for_range) => format!(
            "for {} in {}{}{} {{ {} }}",
            for_range.name,
            render_expr(&for_range.start),
            if for_range.inclusive { "..=" } else { ".." },
            render_expr(&for_range.end),
            render_block(&for_range.body)
        ),
        StmtKind::ForC(for_c) => format!(
            "for {}; {}; {} {{ {} }}",
            render_stmt(&for_c.init),
            render_expr(&for_c.condition),
            render_stmt(&for_c.step),
            render_block(&for_c.body)
        ),
        StmtKind::While { condition, body } => {
            format!(
                "while {} {{ {} }}",
                render_expr(condition),
                render_block(body)
            )
        }
        StmtKind::Loop(body) => format!("loop {{ {} }}", render_block(body)),
    }
}

fn render_let(let_stmt: &bpc_parser::ast::LetStmt) -> String {
    let keyword = match let_stmt.keyword {
        LetKeyword::Let => "let",
        LetKeyword::Var => "var",
        LetKeyword::Const => "const",
    };
    let mut text = keyword.to_owned();
    if let_stmt.mutable {
        text.push_str(" mut");
    }
    text.push(' ');
    text.push_str(&let_stmt.name);
    if let Some(ty) = &let_stmt.ty {
        text.push_str(": ");
        text.push_str(&render_type(ty));
    }
    if let Some(init) = &let_stmt.init {
        text.push_str(" = ");
        text.push_str(&render_expr(init));
    }
    text.push(';');
    text
}

fn render_sizeof(operand: &SizeofOperand) -> String {
    match operand {
        SizeofOperand::Type(ty) => render_type(ty),
        SizeofOperand::Expr(expr) => render_expr(expr),
    }
}

fn render_pattern(pattern: &Pattern) -> String {
    match pattern {
        Pattern::Wildcard => "_".to_owned(),
        Pattern::Identifier(name) => name.clone(),
        Pattern::Literal(literal) => render_literal(literal),
        Pattern::Path(path) => path.join("::"),
        Pattern::Variant { path, fields } => {
            let fields: Vec<String> = fields.iter().map(render_pattern).collect();
            format!("{}({})", path.join("::"), fields.join(", "))
        }
    }
}

fn render_literal(literal: &Literal) -> String {
    match literal {
        Literal::Int(text) | Literal::Float(text) => text.clone(),
        Literal::Bool(value) => value.to_string(),
        Literal::String(text) => format!("\"{text}\""),
        Literal::Char(text) => format!("'{text}'"),
        Literal::Byte(text) => format!("b'{text}'"),
        Literal::ByteString(text) => format!("b\"{text}\""),
        Literal::Null => "null".to_owned(),
    }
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

fn assign_text(op: AssignOp) -> &'static str {
    match op {
        AssignOp::Assign => "=",
        AssignOp::AddAssign => "+=",
        AssignOp::SubtractAssign => "-=",
        AssignOp::MultiplyAssign => "*=",
        AssignOp::DivideAssign => "/=",
        AssignOp::RemainderAssign => "%=",
        AssignOp::BitAndAssign => "&=",
        AssignOp::BitOrAssign => "|=",
        AssignOp::BitXorAssign => "^=",
        AssignOp::ShiftLeftAssign => "<<=",
        AssignOp::ShiftRightAssign => ">>=",
    }
}
