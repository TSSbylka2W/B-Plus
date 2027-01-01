const MAX_PBE_CANDIDATES: usize = 8;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Atom {
    Int(i64),
    Bool(bool),
    Str(String),
    Ints(Vec<i64>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Expected {
    Plain(Atom),
    Opt(Option<Atom>),
    Res(Result<Atom, Atom>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Case {
    pub args: Vec<Atom>,
    pub expected: Expected,
}

#[derive(Clone, PartialEq)]
pub enum E {
    Const(i64),
    Var(usize),
    Bool(bool),
    Bin(String, Box<Self>, Box<Self>),
    If(Box<Self>, Box<Self>, Box<Self>),
}

fn wrapped<'a>(text: &'a str, head: &str) -> Option<&'a str> {
    text.strip_prefix(head)?.strip_suffix(')').map(str::trim)
}

pub fn parse_atom(text: &str) -> Option<Atom> {
    let trimmed = text.trim();
    if trimmed == "true" {
        return Some(Atom::Bool(true));
    }
    if trimmed == "false" {
        return Some(Atom::Bool(false));
    }
    trimmed
        .parse::<i64>()
        .ok()
        .map(Atom::Int)
        .or_else(|| crate::neuro_agent_cegis_literal::parse_string(trimmed).map(Atom::Str))
        .or_else(|| crate::neuro_agent_cegis_literal::parse_ints(trimmed).map(Atom::Ints))
}

pub fn parse_expected(text: &str) -> Option<Expected> {
    let trimmed = text.trim();
    if trimmed == "None" {
        return Some(Expected::Opt(None));
    }
    if let Some(inner) = wrapped(trimmed, "Some(") {
        return parse_atom(inner).map(|atom| Expected::Opt(Some(atom)));
    }
    if let Some(inner) = wrapped(trimmed, "Ok(") {
        return parse_atom(inner).map(|atom| Expected::Res(Ok(atom)));
    }
    if let Some(inner) = wrapped(trimmed, "Err(") {
        return parse_atom(inner).map(|atom| Expected::Res(Err(atom)));
    }
    parse_atom(trimmed).map(Expected::Plain)
}

pub fn eval_int(expr: &E, args: &[Atom]) -> Option<i64> {
    match expr {
        E::Const(value) => Some(*value),
        E::Var(index) => match args.get(*index) {
            Some(Atom::Int(value)) => Some(*value),
            _ => None,
        },
        E::Bool(_) => None,
        E::If(cond, then, other) => {
            crate::neuro_agent_cegis_if::eval_if_int(cond, then, other, args)
        }
        E::Bin(op, left, right) => {
            let a = eval_int(left, args)?;
            let b = eval_int(right, args)?;
            match op.as_str() {
                "+" => a.checked_add(b),
                "-" => a.checked_sub(b),
                "*" => a.checked_mul(b),
                "&" => Some(a & b),
                "|" => Some(a | b),
                "^" => Some(a ^ b),
                "<<" if (0..64).contains(&b) => Some(a.wrapping_shl(u32::try_from(b).ok()?)),
                ">>" if (0..64).contains(&b) => Some(a.wrapping_shr(u32::try_from(b).ok()?)),
                "/" if b != 0 => a.checked_div(b),
                "%" if b != 0 => a.checked_rem(b),
                _ => None,
            }
        }
    }
}

pub fn eval_bool(expr: &E, args: &[Atom]) -> Option<bool> {
    match expr {
        E::Bool(value) => Some(*value),
        E::Var(index) => match args.get(*index) {
            Some(Atom::Bool(value)) => Some(*value),
            _ => None,
        },
        E::Bin(op, left, right) if op == "&&" || op == "||" => {
            let a = eval_bool(left, args)?;
            let b = eval_bool(right, args)?;
            Some(if op == "&&" { a && b } else { a || b })
        }
        E::Bin(op, left, right) => {
            let a = eval_int(left, args)?;
            let b = eval_int(right, args)?;
            match op.as_str() {
                "==" => Some(a == b),
                "!=" => Some(a != b),
                "<" => Some(a < b),
                "<=" => Some(a <= b),
                ">" => Some(a > b),
                ">=" => Some(a >= b),
                _ => None,
            }
        }
        E::If(cond, then, other) => {
            crate::neuro_agent_cegis_if::eval_if_bool(cond, then, other, args)
        }
        E::Const(_) => None,
    }
}

pub fn render(expr: &E, names: &[String], else_kw: &str) -> String {
    match expr {
        E::Const(value) => value.to_string(),
        E::Var(index) => names.get(*index).cloned().unwrap_or_else(|| "0".to_owned()),
        E::Bool(value) => value.to_string(),
        E::Bin(op, left, right) => {
            format!(
                "({} {op} {})",
                render(left, names, else_kw),
                render(right, names, else_kw)
            )
        }
        E::If(cond, then, other) => {
            crate::neuro_agent_cegis_if::render_if(cond, then, other, names, else_kw)
        }
    }
}

fn int_leaves(args: &[Atom]) -> Vec<E> {
    let mut out: Vec<E> = (0..args.len())
        .filter(|index| matches!(args.get(*index), Some(Atom::Int(_))))
        .map(E::Var)
        .collect();
    for value in [0_i64, 1, 2, 4, 8, 16, 31, 32, 63, 64, 127, 128, 255] {
        out.push(E::Const(value));
    }
    out
}

fn push_match(out: &mut Vec<E>, expr: E) -> bool {
    out.push(expr);
    out.len() >= MAX_PBE_CANDIDATES
}

fn simple_int_matches(vars: &[E], leaves: &[E], args: &[Atom], target: i64) -> Vec<E> {
    let mut out = Vec::new();
    for leaf in leaves {
        if eval_int(leaf, args) == Some(target) && push_match(&mut out, leaf.clone()) {
            return out;
        }
    }
    for var in vars {
        for leaf in leaves {
            for op in ["+", "-", "*", "/", "%", "&", "|", "^"] {
                let expr = E::Bin(op.to_owned(), Box::new(var.clone()), Box::new(leaf.clone()));
                if eval_int(&expr, args) == Some(target) && push_match(&mut out, expr) {
                    return out;
                }
                let flipped = E::Bin(op.to_owned(), Box::new(leaf.clone()), Box::new(var.clone()));
                if eval_int(&flipped, args) == Some(target) && push_match(&mut out, flipped) {
                    return out;
                }
            }
        }
    }
    out
}

fn deep_int_matches(vars: &[E], leaves: &[E], args: &[Atom], target: i64) -> Vec<E> {
    let small = [
        E::Const(0),
        E::Const(1),
        E::Const(2),
        E::Const(4),
        E::Const(8),
        E::Const(16),
        E::Const(32),
        E::Const(64),
    ];
    let mut out = Vec::new();
    for var in vars {
        for leaf in leaves {
            for inner_leaf in &small {
                for op in ["+", "-", "&", "|", "^"] {
                    let inner = E::Bin(
                        op.to_owned(),
                        Box::new(leaf.clone()),
                        Box::new(inner_leaf.clone()),
                    );
                    let outer = E::Bin(op.to_owned(), Box::new(var.clone()), Box::new(inner));
                    if eval_int(&outer, args) == Some(target) && push_match(&mut out, outer) {
                        return out;
                    }
                }
            }
        }
    }
    out
}

fn shift_int_matches(vars: &[E], leaves: &[E], args: &[Atom], target: i64) -> Vec<E> {
    let small = [
        E::Const(1),
        E::Const(2),
        E::Const(4),
        E::Const(8),
        E::Const(16),
        E::Const(32),
    ];
    let mut out = Vec::new();
    for var in vars {
        for leaf in leaves {
            for shift in &small {
                for op in ["<<", ">>"] {
                    let inner = E::Bin(
                        op.to_owned(),
                        Box::new(leaf.clone()),
                        Box::new(shift.clone()),
                    );
                    for outer_op in ["|", "+", "^"] {
                        let outer = E::Bin(
                            outer_op.to_owned(),
                            Box::new(var.clone()),
                            Box::new(inner.clone()),
                        );
                        if eval_int(&outer, args) == Some(target) && push_match(&mut out, outer) {
                            return out;
                        }
                    }
                }
            }
        }
    }
    out
}

pub fn collect_int_matches(args: &[Atom], target: i64) -> Vec<E> {
    let leaves = int_leaves(args);
    let vars: Vec<E> = leaves
        .iter()
        .filter(|item| matches!(item, E::Var(_)))
        .cloned()
        .collect();
    let mut out = simple_int_matches(&vars, &leaves, args, target);
    if out.len() >= MAX_PBE_CANDIDATES {
        return out;
    }
    out.extend(deep_int_matches(&vars, &leaves, args, target));
    if out.len() >= MAX_PBE_CANDIDATES {
        out.truncate(MAX_PBE_CANDIDATES);
        return out;
    }
    out.extend(shift_int_matches(&vars, &leaves, args, target));
    out.truncate(MAX_PBE_CANDIDATES);
    out
}

pub fn collect_bool_matches(args: &[Atom], target: bool) -> Vec<E> {
    let leaves = int_leaves(args);
    let mut out = vec![E::Bool(target)];
    for var in 0..args.len() {
        if matches!(args.get(var), Some(Atom::Bool(_))) {
            let expr = E::Var(var);
            if eval_bool(&expr, args) == Some(target) {
                out.push(expr);
            }
        }
    }
    for left in &leaves {
        for right in &leaves {
            for op in ["==", "!=", "<", "<=", ">", ">="] {
                let expr = E::Bin(
                    op.to_owned(),
                    Box::new(left.clone()),
                    Box::new(right.clone()),
                );
                if eval_bool(&expr, args) == Some(target) && out.len() < MAX_PBE_CANDIDATES {
                    out.push(expr);
                }
            }
        }
    }
    out
}

pub fn atom_parts(expected: &Expected) -> Option<(&Atom, &str, &str)> {
    match expected {
        Expected::Plain(atom) => Some((atom, "", "")),
        Expected::Opt(Some(atom)) => Some((atom, "Some(", ")")),
        Expected::Res(Ok(atom)) => Some((atom, "Ok(", ")")),
        Expected::Res(Err(atom)) => Some((atom, "Err(", ")")),
        Expected::Opt(None) => None,
    }
}
