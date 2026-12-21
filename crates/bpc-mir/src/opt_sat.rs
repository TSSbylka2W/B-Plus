use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

const MAX_CEGIS_ROUNDS: usize = 12;
const MAX_NVARS: u8 = 3;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SatExpr {
    Var(u8),
    Const(bool),
    Not(Box<Self>),
    Binary(BinaryOp, Box<Self>, Box<Self>),
}

impl SatExpr {
    pub fn signature(&self, nvars: u8) -> u8 {
        let mut result = 0_u8;
        let rows = 1_u32 << nvars;
        for assignment in 0..rows {
            if self.eval(assignment) {
                result |= 1_u8 << assignment;
            }
        }
        result
    }

    fn eval(&self, assignment: u32) -> bool {
        match self {
            Self::Var(index) => (assignment >> index) & 1 != 0,
            Self::Const(value) => *value,
            Self::Not(inner) => !inner.eval(assignment),
            Self::Binary(op, left, right) => {
                let a = left.eval(assignment);
                let b = right.eval(assignment);
                match op {
                    BinaryOp::BitAnd => a && b,
                    BinaryOp::BitOr => a || b,
                    BinaryOp::BitXor => a != b,
                    _ => false,
                }
            }
        }
    }
}

pub fn op_supported(op: BinaryOp) -> bool {
    matches!(op, BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor)
}

fn row_mask(nvars: u8) -> u8 {
    let rows = 1_u32 << nvars;
    if rows >= 8 {
        u8::MAX
    } else {
        (1_u8 << rows) - 1
    }
}

fn variable_signature(index: u8, nvars: u8) -> u8 {
    let mut result = 0_u8;
    let rows = 1_u32 << nvars;
    for assignment in 0..rows {
        if (assignment >> index) & 1 != 0 {
            result |= 1_u8 << assignment;
        }
    }
    result
}

fn combine(op: BinaryOp, a: u8, b: u8, mask: u8) -> u8 {
    let value = match op {
        BinaryOp::BitAnd => a & b,
        BinaryOp::BitOr => a | b,
        BinaryOp::BitXor => a ^ b,
        _ => 0,
    };
    value & mask
}

fn seed_level(level: &mut HashMap<u8, SatExpr>, nvars: u8, mask: u8, mask_zero: bool) {
    level.insert(0, SatExpr::Const(false));
    if !mask_zero {
        level.insert(mask, SatExpr::Const(true));
    }
    for index in 0..nvars {
        let sig = variable_signature(index, nvars) & mask;
        level.entry(sig).or_insert(SatExpr::Var(index));
    }
}

fn unary_level(previous: &HashMap<u8, SatExpr>, mask: u8) -> HashMap<u8, SatExpr> {
    let mut next = HashMap::new();
    for (sig, expr) in previous {
        let masked = (!*sig) & mask;
        next.entry(masked)
            .or_insert_with(|| SatExpr::Not(Box::new(expr.clone())));
    }
    next
}

fn binary_level(
    levels: &[HashMap<u8, SatExpr>],
    cost: usize,
    mask: u8,
    max_entries: usize,
) -> HashMap<u8, SatExpr> {
    let mut next = HashMap::new();
    let ops = [BinaryOp::BitAnd, BinaryOp::BitOr, BinaryOp::BitXor];
    for left_cost in 0..cost {
        let right_cost = cost - 1 - left_cost;
        let Some(left) = levels.get(left_cost) else {
            continue;
        };
        let Some(right) = levels.get(right_cost) else {
            continue;
        };
        for (a_sig, a_expr) in left {
            for (b_sig, b_expr) in right {
                for op in ops {
                    let sig = combine(op, *a_sig, *b_sig, mask);
                    if next.len() >= max_entries && !next.contains_key(&sig) {
                        continue;
                    }
                    next.entry(sig).or_insert_with(|| {
                        SatExpr::Binary(op, Box::new(a_expr.clone()), Box::new(b_expr.clone()))
                    });
                }
            }
        }
    }
    next
}

fn synthesize_masked(target: u8, nvars: u8, max_cost: usize, mask: u8) -> Option<SatExpr> {
    let mask_zero = mask == 0;
    let mut levels: Vec<HashMap<u8, SatExpr>> = Vec::new();
    let mut level = HashMap::new();
    seed_level(&mut level, nvars, mask, mask_zero);
    let wanted = target & mask;
    if let Some(expr) = level.get(&wanted) {
        return Some(expr.clone());
    }
    levels.push(level);
    for cost in 1..=max_cost {
        let previous = levels.last()?;
        let mut next = unary_level(previous, mask);
        let binary = binary_level(&levels, cost, mask, 256);
        for (sig, expr) in binary {
            next.entry(sig).or_insert(expr);
        }
        if let Some(expr) = next.get(&wanted) {
            return Some(expr.clone());
        }
        levels.push(next);
    }
    None
}

pub fn synthesize_cegis(target: u8, nvars: u8, max_cost: usize) -> Option<SatExpr> {
    if nvars > MAX_NVARS {
        return None;
    }
    let full = row_mask(nvars);
    let rows = 1_u32 << nvars;
    let last = u8::try_from(rows.saturating_sub(1)).ok()?;
    let mut mask = 1_u8 | (1_u8 << last);
    mask &= full;
    for _ in 0..MAX_CEGIS_ROUNDS {
        let candidate = synthesize_masked(target, nvars, max_cost, mask)?;
        let signature = candidate.signature(nvars);
        if signature == target {
            return Some(candidate);
        }
        let difference = (signature ^ target) & !mask & full;
        if difference == 0 {
            return None;
        }
        let row = u8::try_from(difference.trailing_zeros()).ok()?;
        mask |= 1_u8 << row;
    }
    None
}
