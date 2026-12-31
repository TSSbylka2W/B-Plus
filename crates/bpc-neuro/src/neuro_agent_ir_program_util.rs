use crate::neuro_agent_ir::IrExpr;
use crate::neuro_agent_ir::IrStmt;
use crate::neuro_agent_ir_parse::parse_expr_text;
use crate::neuro_agent_ir_synth::{strip_prefix_ci, trim_clause};

pub struct ProgramParts {
    pub globals: Vec<(String, String, i64)>,
    pub stmts: Vec<IrStmt>,
    pub looped: bool,
}

pub fn int(value: i64) -> IrExpr {
    IrExpr::Int(value)
}

pub fn var(name: &str) -> IrExpr {
    IrExpr::Var(name.to_owned())
}

pub fn bin(op: &str, left: IrExpr, right: IrExpr) -> IrExpr {
    IrExpr::Binary(op.to_owned(), Box::new(left), Box::new(right))
}

pub fn call(name: &str, args: Vec<IrExpr>) -> IrExpr {
    IrExpr::Call(name.to_owned(), args)
}

pub fn rename_var(expr: &IrExpr, from: &str, to: &str) -> IrExpr {
    match expr {
        IrExpr::Var(name) if name == from => IrExpr::Var(to.to_owned()),
        IrExpr::Var(name) => IrExpr::Var(name.clone()),
        IrExpr::Int(value) => IrExpr::Int(*value),
        IrExpr::Bool(value) => IrExpr::Bool(*value),
        IrExpr::Unary(op, inner) => {
            IrExpr::Unary(op.clone(), Box::new(rename_var(inner, from, to)))
        }
        IrExpr::Binary(op, left, right) => IrExpr::Binary(
            op.clone(),
            Box::new(rename_var(left, from, to)),
            Box::new(rename_var(right, from, to)),
        ),
        IrExpr::Call(name, args) => IrExpr::Call(
            name.clone(),
            args.iter().map(|arg| rename_var(arg, from, to)).collect(),
        ),
        IrExpr::Field(base, field) => {
            IrExpr::Field(Box::new(rename_var(base, from, to)), field.clone())
        }
        IrExpr::Cond(cond, then_expr, else_expr) => IrExpr::Cond(
            Box::new(rename_var(cond, from, to)),
            Box::new(rename_var(then_expr, from, to)),
            Box::new(rename_var(else_expr, from, to)),
        ),
        IrExpr::Index(base, index) => IrExpr::Index(
            Box::new(rename_var(base, from, to)),
            Box::new(rename_var(index, from, to)),
        ),
        IrExpr::Method(base, name, args) => IrExpr::Method(
            Box::new(rename_var(base, from, to)),
            name.clone(),
            args.iter().map(|arg| rename_var(arg, from, to)).collect(),
        ),
        IrExpr::Cast(inner, ty) => {
            IrExpr::Cast(Box::new(rename_var(inner, from, to)), ty.clone())
        }
    }
}

pub fn guard(cond: IrExpr, ret: IrExpr) -> IrStmt {
    IrStmt::Guard { cond, ret }
}

pub fn let_stmt(name: &str, expr: IrExpr) -> IrStmt {
    IrStmt::Let {
        name: name.to_owned(),
        ty: String::new(),
        expr,
    }
}

pub fn var_stmt(name: &str, expr: IrExpr) -> IrStmt {
    IrStmt::Var {
        name: name.to_owned(),
        ty: String::new(),
        expr,
    }
}

pub fn assign(name: &str, expr: IrExpr) -> IrStmt {
    IrStmt::Assign {
        name: name.to_owned(),
        expr,
    }
}

pub fn return_stmt(expr: IrExpr) -> IrStmt {
    IrStmt::Return(expr)
}

pub fn if_stmt(cond: IrExpr, body: Vec<IrStmt>) -> IrStmt {
    IrStmt::If { cond, body }
}

pub fn while_stmt(cond: IrExpr, body: Vec<IrStmt>) -> IrStmt {
    IrStmt::While { cond, body }
}

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

pub fn fold_known(text: &str, known: &[String]) -> String {
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut index = 0_usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_alphabetic() || byte == b'_' {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index = index.saturating_add(1);
            }
            let word = text.get(start..index).unwrap_or("");
            let canonical = known
                .iter()
                .find(|item| item.eq_ignore_ascii_case(word))
                .map_or(word, String::as_str);
            out.push_str(canonical);
            continue;
        }
        if byte.is_ascii() {
            out.push(char::from(byte));
            index = index.saturating_add(1);
        } else if let Some(ch) = text.get(index..).and_then(|rest| rest.chars().next()) {
            out.push(ch);
            index = index.saturating_add(ch.len_utf8());
        } else {
            break;
        }
    }
    out
}

pub fn normalize_logic(text: &str) -> String {
    text.replace(" and ", " && ")
        .replace(" or ", " || ")
        .replace(" mod ", " % ")
}

pub fn parse_expr_prose(text: &str, known: &[String]) -> Option<IrExpr> {
    let cleaned = trim_clause(text.trim());
    let folded = fold_known(cleaned, known);
    let logic = normalize_logic(&folded);
    parse_expr_text(trim_clause(&logic))
}

pub fn strip_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    strip_prefix_ci(text.trim(), prefix)
}

pub fn split_top<'a>(text: &'a str, delims: &[char]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut depth = 0_i64;
    let mut start = 0_usize;
    for (index, ch) in text.char_indices() {
        match ch {
            '(' | '[' | '{' => depth = depth.saturating_add(1),
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && delims.contains(&ch) {
            if let Some(part) = text.get(start..index)
                && !part.trim().is_empty()
            {
                out.push(part);
            }
            start = index.saturating_add(ch.len_utf8());
        }
    }
    if let Some(part) = text.get(start..)
        && !part.trim().is_empty()
    {
        out.push(part);
    }
    out
}

pub fn split_periods(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0_usize;
    for (index, ch) in text.char_indices() {
        if ch != '.' {
            continue;
        }
        let boundary = bytes
            .get(index.saturating_add(1))
            .is_none_or(|next| next.is_ascii_whitespace());
        if boundary {
            if let Some(part) = text.get(start..index)
                && !part.trim().is_empty()
            {
                out.push(part);
            }
            start = index.saturating_add(1);
        }
    }
    if let Some(part) = text.get(start..)
        && !part.trim().is_empty()
    {
        out.push(part);
    }
    out
}

pub fn find_ident_after<'a>(text: &'a str, lower: &str, marker: &str) -> Option<&'a str> {
    let position = lower.find(marker)?;
    let rest = text.get(position.saturating_add(marker.len())..)?.trim_start();
    let bytes = rest.as_bytes();
    let mut end = 0_usize;
    while end < bytes.len() && is_ident_char(bytes[end]) {
        end = end.saturating_add(1);
    }
    rest.get(..end).filter(|item| !item.is_empty())
}
