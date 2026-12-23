use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

const MAX_CEGIS_ROUNDS: usize = 12;
const MAX_NVARS: u8 = 5;
const MAX_LEVEL_ENTRIES: usize = 512;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SatExpr {
    Var(u8),
    Const(bool),
    Not(Box<Self>),
    Binary(BinaryOp, Box<Self>, Box<Self>),
}

impl SatExpr {
    pub fn signature(&self, nvars: u8) -> u32 {
        let mut result = 0_u32;
        let rows = 1_u32 << nvars;
        for assignment in 0..rows {
            if self.eval(assignment) {
                result |= 1_u32 << assignment;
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

fn row_mask(nvars: u8) -> u32 {
    let rows = 1_u32 << nvars;
    if rows >= 32 {
        u32::MAX
    } else {
        (1_u32 << rows) - 1
    }
}

fn variable_signature(index: u8, nvars: u8) -> u32 {
    let mut result = 0_u32;
    let rows = 1_u32 << nvars;
    for assignment in 0..rows {
        if (assignment >> index) & 1 != 0 {
            result |= 1_u32 << assignment;
        }
    }
    result
}

fn combine(op: BinaryOp, a: u32, b: u32, mask: u32) -> u32 {
    let value = match op {
        BinaryOp::BitAnd => a & b,
        BinaryOp::BitOr => a | b,
        BinaryOp::BitXor => a ^ b,
        _ => 0,
    };
    value & mask
}

fn seed_level(level: &mut HashMap<u32, SatExpr>, nvars: u8, mask: u32, mask_zero: bool) {
    level.insert(0, SatExpr::Const(false));
    if !mask_zero {
        level.insert(mask, SatExpr::Const(true));
    }
    for index in 0..nvars {
        let sig = variable_signature(index, nvars) & mask;
        level.entry(sig).or_insert(SatExpr::Var(index));
    }
}

fn unary_level(previous: &HashMap<u32, SatExpr>, mask: u32) -> HashMap<u32, SatExpr> {
    let mut next = HashMap::new();
    for (sig, expr) in previous {
        let masked = (!*sig) & mask;
        next.entry(masked)
            .or_insert_with(|| SatExpr::Not(Box::new(expr.clone())));
    }
    next
}

fn binary_level(
    levels: &[HashMap<u32, SatExpr>],
    cost: usize,
    mask: u32,
    max_entries: usize,
) -> HashMap<u32, SatExpr> {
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

fn synthesize_masked(target: u32, nvars: u8, max_cost: usize, mask: u32) -> Option<SatExpr> {
    let mask_zero = mask == 0;
    let mut levels: Vec<HashMap<u32, SatExpr>> = Vec::new();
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
        let binary = binary_level(&levels, cost, mask, MAX_LEVEL_ENTRIES);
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

pub fn synthesize_cegis(target: u32, nvars: u8, max_cost: usize) -> Option<SatExpr> {
    if nvars > MAX_NVARS {
        return None;
    }
    let full = row_mask(nvars);
    let rows = 1_u32 << nvars;
    let last = rows.saturating_sub(1);
    let mut mask = 1_u32 | (1_u32 << last);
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
        let row = difference.trailing_zeros();
        mask |= 1_u32 << row;
    }
    None
}
