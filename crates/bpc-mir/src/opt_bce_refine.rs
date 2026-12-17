use crate::ids::MirVReg;
use crate::opt_range::{Range, get, set};
use bpc_parser::ast::BinaryOp;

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

pub fn refine(state: &mut [Range], compare: Option<Compare>, positive: bool) -> bool {
    let Some(compare) = compare else {
        return true;
    };
    let Some(relation) = relation(compare.op, positive) else {
        return true;
    };
    let left = get(state, compare.left);
    let right = get(state, compare.right);
    let Some((new_left, new_right)) = constrain(relation, left, right) else {
        return false;
    };
    set(state, compare.left, new_left);
    set(state, compare.right, new_right);
    true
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
