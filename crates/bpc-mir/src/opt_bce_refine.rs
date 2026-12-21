use crate::ids::MirVReg;
use crate::opt_range::{Range, get, set};
use bpc_parser::ast::BinaryOp;
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Compare {
    pub op: BinaryOp,
    pub left: MirVReg,
    pub right: MirVReg,
}

#[derive(Clone, Copy)]
enum Relation {
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
}

pub fn refine(
    state: &mut [Range],
    compare: Option<Compare>,
    positive: bool,
    products: Option<&HashMap<MirVReg, (MirVReg, MirVReg)>>,
) -> bool {
    let Some(compare) = compare else {
        return true;
    };
    let Some(relation) = relation(compare.op, positive) else {
        return true;
    };
    let old_left = get(state, compare.left);
    let old_right = get(state, compare.right);
    let Some((new_left, new_right)) = constrain(relation, old_left, old_right) else {
        return false;
    };
    set(state, compare.left, new_left);
    set(state, compare.right, new_right);
    let Some(products) = products else {
        return true;
    };
    if new_left.hi < old_left.hi && !refine_product(state, compare.left, new_left.hi, products) {
        return false;
    }
    if new_right.hi < old_right.hi && !refine_product(state, compare.right, new_right.hi, products)
    {
        return false;
    }
    true
}

fn refine_product(
    state: &mut [Range],
    reg: MirVReg,
    bound: i64,
    products: &HashMap<MirVReg, (MirVReg, MirVReg)>,
) -> bool {
    let Some(&(first, second)) = products.get(&reg) else {
        return true;
    };
    if bound < 0 {
        return true;
    }
    let left = get(state, first);
    let right = get(state, second);
    if left.lo < 0 || right.lo < 0 || left.hi.checked_mul(right.hi).is_none() {
        return true;
    }
    if first == second {
        let limit = isqrt(bound);
        if limit < left.lo {
            return false;
        }
        if limit < left.hi {
            set(
                state,
                first,
                Range {
                    lo: left.lo,
                    hi: limit,
                },
            );
        }
        return true;
    }
    let mut left = left;
    let mut right = right;
    if left.lo > 0 {
        let limit = bound / left.lo;
        if limit < right.lo {
            return false;
        }
        if limit < right.hi {
            right.hi = limit;
            set(state, second, right);
        }
    }
    if right.lo > 0 {
        let limit = bound / right.lo;
        if limit < left.lo {
            return false;
        }
        if limit < left.hi {
            left.hi = limit;
            set(state, first, left);
        }
    }
    true
}

fn isqrt(value: i64) -> i64 {
    if value <= 0 {
        return 0;
    }
    let mut low: i64 = 0;
    let mut high: i64 = 3_037_000_500.min(value.saturating_add(1));
    while low + 1 < high {
        let mid = low + ((high - low) >> 1);
        if mid.checked_mul(mid).is_some_and(|square| square <= value) {
            low = mid;
        } else {
            high = mid;
        }
    }
    low
}

fn constrain(relation: Relation, left: Range, right: Range) -> Option<(Range, Range)> {
    let mut new_left = left;
    let mut new_right = right;
    match relation {
        Relation::Less => {
            new_left.hi = new_left.hi.min(right.hi.checked_sub(1)?);
            new_right.lo = new_right.lo.max(left.lo.checked_add(1)?);
        }
        Relation::LessEqual => {
            new_left.hi = new_left.hi.min(right.hi);
            new_right.lo = new_right.lo.max(left.lo);
        }
        Relation::Greater => {
            new_left.lo = new_left.lo.max(right.lo.checked_add(1)?);
            new_right.hi = new_right.hi.min(left.hi.checked_sub(1)?);
        }
        Relation::GreaterEqual => {
            new_left.lo = new_left.lo.max(right.lo);
            new_right.hi = new_right.hi.min(left.hi);
        }
        Relation::Equal => {
            let lo = left.lo.max(right.lo);
            let hi = left.hi.min(right.hi);
            new_left = Range { lo, hi };
            new_right = Range { lo, hi };
        }
        Relation::NotEqual => {
            if left.lo == left.hi && left.lo == right.lo && left.hi == right.hi {
                return None;
            }
        }
    }
    if new_left.lo > new_left.hi || new_right.lo > new_right.hi {
        return None;
    }
    Some((new_left, new_right))
}

fn relation(op: BinaryOp, positive: bool) -> Option<Relation> {
    let relation = match op {
        BinaryOp::Less => Relation::Less,
        BinaryOp::LessEqual => Relation::LessEqual,
        BinaryOp::Greater => Relation::Greater,
        BinaryOp::GreaterEqual => Relation::GreaterEqual,
        BinaryOp::Equal => Relation::Equal,
        BinaryOp::NotEqual => Relation::NotEqual,
        _ => return None,
    };
    if positive {
        return Some(relation);
    }
    Some(match relation {
        Relation::Less => Relation::GreaterEqual,
        Relation::LessEqual => Relation::Greater,
        Relation::Greater => Relation::LessEqual,
        Relation::GreaterEqual => Relation::Less,
        Relation::Equal => Relation::NotEqual,
        Relation::NotEqual => Relation::Equal,
    })
}
