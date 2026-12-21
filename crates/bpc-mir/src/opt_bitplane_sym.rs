use crate::opt_bitplane_order::canonical_order;
use bpc_parser::ast::BinaryOp;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Value {
    Bytes(Vec<u64>),
    Unknown(u64),
    Not(Box<Self>),
    Bin(BinaryOp, Box<Self>, Box<Self>),
}

pub fn zero_words(words: usize) -> Value {
    Value::Bytes(vec![0; words])
}

pub fn ones_words(words: usize) -> Value {
    Value::Bytes(vec![u64::MAX; words])
}

pub fn simplify_not(value: Value) -> Value {
    match value {
        Value::Bytes(mut data) => {
            for word in &mut data {
                *word = !*word;
            }
            Value::Bytes(data)
        }
        Value::Not(inner) => *inner,
        other => Value::Not(Box::new(other)),
    }
}

pub fn supported_binary(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Add | BinaryOp::Subtract | BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor
    )
}

pub fn binary_value(
    op: BinaryOp,
    left: Value,
    right: Value,
    words: usize,
    element_bytes: usize,
    lanes: usize,
) -> Value {
    let (left, right) = match op {
        BinaryOp::Add | BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => {
            canonical_order(left, right)
        }
        _ => (left, right),
    };
    if let (Value::Bytes(left_data), Value::Bytes(right_data)) = (&left, &right)
        && let Some(data) = fold_bytes(op, left_data, right_data, words, element_bytes, lanes)
    {
        return Value::Bytes(data);
    }
    if left == right {
        return match op {
            BinaryOp::BitXor | BinaryOp::Subtract => zero_words(words),
            BinaryOp::BitAnd | BinaryOp::BitOr => left,
            _ => binary_op(op, left, right),
        };
    }
    if let Some(result) = complement_identity(op, &left, &right, words) {
        return result;
    }
    if let Some(result) = neutral_identity(op, left.clone(), right.clone(), words) {
        return result;
    }
    if let (Value::Not(a), Value::Not(b)) = (&left, &right) {
        return match op {
            BinaryOp::BitAnd => Value::Not(Box::new(binary_value(
                BinaryOp::BitOr,
                (**a).clone(),
                (**b).clone(),
                words,
                element_bytes,
                lanes,
            ))),
            BinaryOp::BitOr => Value::Not(Box::new(binary_value(
                BinaryOp::BitAnd,
                (**a).clone(),
                (**b).clone(),
                words,
                element_bytes,
                lanes,
            ))),
            BinaryOp::BitXor => binary_value(
                BinaryOp::BitXor,
                (**a).clone(),
                (**b).clone(),
                words,
                element_bytes,
                lanes,
            ),
            _ => binary_op(op, left, right),
        };
    }
    binary_op(op, left, right)
}

fn binary_op(op: BinaryOp, left: Value, right: Value) -> Value {
    Value::Bin(op, Box::new(left), Box::new(right))
}

fn is_zero(value: &Value) -> bool {
    matches!(value, Value::Bytes(data) if data.iter().all(|word| *word == 0))
}

fn is_ones(value: &Value) -> bool {
    matches!(value, Value::Bytes(data) if data.iter().all(|word| *word == u64::MAX))
}

fn complement_identity(op: BinaryOp, left: &Value, right: &Value, words: usize) -> Option<Value> {
    if !is_complement(left, right) {
        return None;
    }
    match op {
        BinaryOp::BitXor | BinaryOp::BitOr => Some(ones_words(words)),
        BinaryOp::BitAnd => Some(zero_words(words)),
        _ => None,
    }
}

fn neutral_identity(op: BinaryOp, left: Value, right: Value, words: usize) -> Option<Value> {
    match op {
        BinaryOp::BitAnd => {
            if is_zero(&left) || is_zero(&right) {
                Some(zero_words(words))
            } else if is_ones(&left) {
                Some(right)
            } else if is_ones(&right) {
                Some(left)
            } else {
                None
            }
        }
        BinaryOp::BitOr => {
            if is_ones(&left) || is_ones(&right) {
                Some(ones_words(words))
            } else if is_zero(&left) {
                Some(right)
            } else if is_zero(&right) {
                Some(left)
            } else {
                None
            }
        }
        BinaryOp::BitXor => {
            if is_zero(&left) {
                Some(right)
            } else if is_zero(&right) {
                Some(left)
            } else if is_ones(&left) {
                Some(simplify_not(right))
            } else if is_ones(&right) {
                Some(simplify_not(left))
            } else {
                None
            }
        }
        BinaryOp::Add => {
            if is_zero(&left) {
                Some(right)
            } else if is_zero(&right) {
                Some(left)
            } else {
                None
            }
        }
        BinaryOp::Subtract => is_zero(&right).then_some(left),
        _ => None,
    }
}

pub fn is_complement(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Not(inner), other) | (other, Value::Not(inner)) => **inner == *other,
        (Value::Bytes(a), Value::Bytes(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| *x == !*y)
        }
        _ => false,
    }
}

fn fold_bytes(
    op: BinaryOp,
    left: &[u64],
    right: &[u64],
    words: usize,
    element_bytes: usize,
    lanes: usize,
) -> Option<Vec<u64>> {
    if left.len() != words || right.len() != words {
        return None;
    }
    match op {
        BinaryOp::BitAnd => Some(left.iter().zip(right).map(|(a, b)| a & b).collect()),
        BinaryOp::BitOr => Some(left.iter().zip(right).map(|(a, b)| a | b).collect()),
        BinaryOp::BitXor => Some(left.iter().zip(right).map(|(a, b)| a ^ b).collect()),
        BinaryOp::Add | BinaryOp::Subtract => {
            fold_lanes(op, left, right, words, element_bytes, lanes)
        }
        _ => None,
    }
}

fn to_bytes(words: &[u64]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(words.len().saturating_mul(8));
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes
}

fn to_words(bytes: &[u8]) -> Vec<u64> {
    let mut words = Vec::with_capacity(bytes.len() / 8);
    for chunk in bytes.as_chunks::<8>().0 {
        words.push(u64::from_le_bytes(*chunk));
    }
    words
}

fn fold_lanes(
    op: BinaryOp,
    left: &[u64],
    right: &[u64],
    words: usize,
    element_bytes: usize,
    lanes: usize,
) -> Option<Vec<u64>> {
    let width = element_bytes;
    if width == 0 || width > 8 || lanes.checked_mul(width)? != words.checked_mul(8)? {
        return None;
    }
    let left_bytes = to_bytes(left);
    let right_bytes = to_bytes(right);
    let mask = if width == 8 {
        u64::MAX
    } else {
        (1_u64 << (width * 8)) - 1
    };
    let mut output = vec![0_u8; left_bytes.len()];
    for lane in 0..lanes {
        let start = lane.checked_mul(width)?;
        let end = start.checked_add(width)?;
        let a = decode(&left_bytes, start, end);
        let b = decode(&right_bytes, start, end);
        let value = match op {
            BinaryOp::Add => a.wrapping_add(b) & mask,
            BinaryOp::Subtract => a.wrapping_sub(b) & mask,
            _ => return None,
        };
        let encoded = value.to_le_bytes();
        output
            .get_mut(start..end)?
            .copy_from_slice(encoded.get(..width)?);
    }
    Some(to_words(&output))
}

fn decode(bytes: &[u8], start: usize, end: usize) -> u64 {
    let mut buffer = [0_u8; 8];
    if let Some(slice) = bytes.get(start..end)
        && let Some(target) = buffer.get_mut(..slice.len())
    {
        target.copy_from_slice(slice);
    }
    u64::from_le_bytes(buffer)
}
