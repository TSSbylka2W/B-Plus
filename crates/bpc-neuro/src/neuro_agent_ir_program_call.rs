use crate::neuro_agent_ir::IrExpr;
use crate::neuro_agent_ir_program_util::{
    ProgramParts, parse_expr_prose, return_stmt, split_periods,
};

const BUILTINS: [&str; 14] = [
    "abs", "min", "max", "len", "clamp", "Some", "Ok", "Err", "unwrap_or", "push", "pop", "get",
    "is_empty", "clone",
];

fn known_names(params: &[(String, String)]) -> Vec<String> {
    params
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| !name.trim().is_empty())
        .collect()
}

fn return_clause(segment: &str) -> Option<&str> {
    let trimmed = segment.trim();
    let lower = trimmed.to_ascii_lowercase();
    let prefix_len = if lower.starts_with("return ") {
        7
    } else if lower.starts_with("returns ") {
        8
    } else {
        return None;
    };
    trimmed.get(prefix_len..).map(str::trim)
}

fn call_uses_param(expr: &IrExpr, known: &[String]) -> bool {
    match expr {
        IrExpr::Call(_, args) => args.iter().any(|arg| call_uses_param(arg, known)),
        IrExpr::Var(name) => known.iter().any(|item| item == name),
        IrExpr::Unary(_, inner) | IrExpr::Field(inner, _) | IrExpr::Cast(inner, _) => {
            call_uses_param(inner, known)
        }
        IrExpr::Binary(_, left, right) => {
            call_uses_param(left, known) || call_uses_param(right, known)
        }
        IrExpr::Index(base, index) => {
            call_uses_param(base, known) || call_uses_param(index, known)
        }
        IrExpr::Method(base, _, args) => {
            call_uses_param(base, known) || args.iter().any(|arg| call_uses_param(arg, known))
        }
        IrExpr::Cond(cond, then_expr, else_expr) => {
            call_uses_param(cond, known)
                || call_uses_param(then_expr, known)
                || call_uses_param(else_expr, known)
        }
        _ => false,
    }
}

pub fn synth_call(description: &str, params: &[(String, String)]) -> Option<ProgramParts> {
    let known = known_names(params);
    for segment in split_periods(description) {
        let Some(rhs) = return_clause(segment) else {
            continue;
        };
        let Some(expr) = parse_expr_prose(rhs, &known) else {
            continue;
        };
        let IrExpr::Call(name, args) = &expr else {
            continue;
        };
        if args.is_empty()
            || BUILTINS.contains(&name.as_str())
            || !call_uses_param(&expr, &known)
        {
            continue;
        }
        return Some(ProgramParts {
            globals: Vec::new(),
            stmts: vec![return_stmt(expr)],
            looped: false,
        });
    }
    None
}
