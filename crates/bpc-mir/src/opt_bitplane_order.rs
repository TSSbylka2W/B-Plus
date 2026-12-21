use crate::opt_bitplane_sym::Value;
use bpc_parser::ast::BinaryOp;
use std::cmp::Ordering;

pub fn canonical_order(left: Value, right: Value) -> (Value, Value) {
    if compare_values(&left, &right) == Ordering::Greater {
        (right, left)
    } else {
        (left, right)
    }
}

fn op_rank(op: BinaryOp) -> u8 {
    match op {
        BinaryOp::Add => 0,
        BinaryOp::Subtract => 1,
        BinaryOp::Multiply => 2,
        BinaryOp::Divide => 3,
        BinaryOp::Remainder => 4,
        BinaryOp::BitAnd => 5,
        BinaryOp::BitOr => 6,
        BinaryOp::BitXor => 7,
        BinaryOp::ShiftLeft => 8,
        BinaryOp::ShiftRight => 9,
        BinaryOp::Equal => 10,
        BinaryOp::NotEqual => 11,
        BinaryOp::Less => 12,
        BinaryOp::LessEqual => 13,
        BinaryOp::Greater => 14,
        BinaryOp::GreaterEqual => 15,
        BinaryOp::LogicalAnd => 16,
        BinaryOp::LogicalOr => 17,
    }
}

fn value_rank(value: &Value) -> u8 {
    match value {
        Value::Bytes(_) => 0,
        Value::Unknown(_) => 1,
        Value::Not(_) => 2,
        Value::Bin(..) => 3,
    }
}

fn compare_bytes(left: &[u64], right: &[u64]) -> Ordering {
    left.len()
        .cmp(&right.len())
        .then_with(|| left.iter().cmp(right.iter()))
}

fn compare_values(left: &Value, right: &Value) -> Ordering {
    let ranks = value_rank(left).cmp(&value_rank(right));
    if ranks != Ordering::Equal {
        return ranks;
    }
    match (left, right) {
        (Value::Bytes(left_data), Value::Bytes(right_data)) => compare_bytes(left_data, right_data),
        (Value::Unknown(left_id), Value::Unknown(right_id)) => left_id.cmp(right_id),
        (Value::Not(left_inner), Value::Not(right_inner)) => {
            compare_values(left_inner, right_inner)
        }
        (Value::Bin(left_op, left_a, left_b), Value::Bin(right_op, right_a, right_b)) => {
            op_rank(*left_op)
                .cmp(&op_rank(*right_op))
                .then_with(|| compare_values(left_a, right_a))
                .then_with(|| compare_values(left_b, right_b))
        }
        _ => Ordering::Equal,
    }
}
