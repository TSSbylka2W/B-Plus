use crate::neuro_agent_ir::IrExpr;
use crate::neuro_agent_ir_rules::{ParsedRules, RuleStep};

const BUILTINS: [&str; 15] = [
    "abs",
    "min",
    "max",
    "len",
    "clamp",
    "push",
    "pop",
    "get",
    "is_empty",
    "iter",
    "Some",
    "Ok",
    "Err",
    "unwrap_or",
    "cloned",
];

fn collect_vars(expr: &IrExpr, out: &mut Vec<String>) {
    expr.reads(out);
}

fn collect_calls(expr: &IrExpr, out: &mut Vec<String>) {
    match expr {
        IrExpr::Call(name, args) => {
            out.push(name.clone());
            for arg in args {
                collect_calls(arg, out);
            }
        }
        IrExpr::Unary(_, inner) | IrExpr::Field(inner, _) | IrExpr::Cast(inner, _) => {
            collect_calls(inner, out);
        }
        IrExpr::Index(base, index) => {
            collect_calls(base, out);
            collect_calls(index, out);
        }
        IrExpr::Method(base, name, args) => {
            collect_calls(base, out);
            out.push(name.clone());
            for arg in args {
                collect_calls(arg, out);
            }
        }
        IrExpr::Binary(_, left, right) => {
            collect_calls(left, out);
            collect_calls(right, out);
        }
        IrExpr::Cond(cond, then_expr, else_expr) => {
            collect_calls(cond, out);
            collect_calls(then_expr, out);
            collect_calls(else_expr, out);
        }
        IrExpr::Int(_) | IrExpr::Bool(_) | IrExpr::Var(_) => {}
    }
}

fn vault_functions(vault: &str) -> Vec<String> {
    let mut names = Vec::new();
    let bytes = vault.as_bytes();
    let needle = b"fn ";
    let mut index = 0_usize;
    while index + needle.len() <= bytes.len() {
        if bytes.get(index..index + needle.len()) == Some(needle) {
            let mut cursor = index + needle.len();
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor = cursor.saturating_add(1);
            }
            let start = cursor;
            while cursor < bytes.len()
                && (bytes[cursor].is_ascii_alphanumeric() || bytes[cursor] == b'_')
            {
                cursor = cursor.saturating_add(1);
            }
            if let Some(name) = vault.get(start..cursor)
                && !name.is_empty()
            {
                names.push(name.to_owned());
            }
        }
        index = index.saturating_add(1);
    }
    names
}

fn expr_valid(expr: &IrExpr, known: &[String], calls: &[String]) -> bool {
    let mut vars = Vec::new();
    collect_vars(expr, &mut vars);
    if vars
        .iter()
        .any(|name| !known.iter().any(|item| item == name))
    {
        return false;
    }
    let mut used = Vec::new();
    collect_calls(expr, &mut used);
    used.iter()
        .all(|name| BUILTINS.contains(&name.as_str()) || calls.iter().any(|item| item == name))
}

pub fn validate_rules(rules: &mut ParsedRules, params: &[(String, String)], vault: &str) -> bool {
    let calls = vault_functions(vault);
    let mut known: Vec<String> = vec!["None".to_owned()];
    known.extend(params.iter().map(|(name, _)| name.clone()));
    if !rules.steps.is_empty() {
        for step in &rules.steps {
            match step {
                RuleStep::Let { name, expr } => {
                    if !expr_valid(expr, &known, &calls) {
                        return false;
                    }
                    known.push(name.clone());
                }
                RuleStep::Guard { cond, ret } => {
                    if !expr_valid(cond, &known, &calls) || !expr_valid(ret, &known, &calls) {
                        return false;
                    }
                }
            }
        }
        if let Some(fallback) = rules.fallback.as_ref()
            && !expr_valid(fallback, &known, &calls)
        {
            return false;
        }
        return true;
    }
    let mut valid_lets = Vec::new();
    for (name, expr) in std::mem::take(&mut rules.lets) {
        if !expr_valid(&expr, &known, &calls) {
            return false;
        }
        known.push(name.clone());
        valid_lets.push((name, expr));
    }
    rules.lets = valid_lets;
    let guards = rules.guards.clone();
    if guards
        .iter()
        .any(|(cond, ret)| !expr_valid(cond, &known, &calls) || !expr_valid(ret, &known, &calls))
    {
        return false;
    }
    if let Some(fallback) = rules.fallback.as_ref()
        && !expr_valid(fallback, &known, &calls)
    {
        return false;
    }
    true
}
