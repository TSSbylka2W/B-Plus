use bpc_parser::ast::BinaryOp;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Algebra {
    #[default]
    Ring,
    Tropical,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Max,
    Min,
    And,
    Or,
    Xor,
    Shl,
    Shr,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Node {
    Const(i64),
    Var(String),
    Bin(Op, usize, usize),
}

impl Node {
    pub fn cost(&self) -> u32 {
        match self {
            Self::Bin(Op::Mul, _, _) => 2,
            Self::Bin(..) => 1,
            Self::Const(_) | Self::Var(_) => 0,
        }
    }

    pub fn children(&self) -> Option<[usize; 2]> {
        match *self {
            Self::Bin(_, left, right) => Some([left, right]),
            Self::Const(_) | Self::Var(_) => None,
        }
    }

    pub fn canonical(&self, class_of: impl Fn(usize) -> usize) -> Self {
        match self {
            Self::Const(value) => Self::Const(*value),
            Self::Var(name) => Self::Var(name.clone()),
            Self::Bin(op, a, b) => Self::Bin(*op, class_of(*a), class_of(*b)),
        }
    }
}

pub fn passthrough(op: Op) -> BinaryOp {
    match op {
        Op::Add | Op::Max | Op::Min => BinaryOp::Add,
        Op::Sub => BinaryOp::Subtract,
        Op::Mul => BinaryOp::Multiply,
        Op::And => BinaryOp::BitAnd,
        Op::Or => BinaryOp::BitOr,
        Op::Xor => BinaryOp::BitXor,
        Op::Shl => BinaryOp::ShiftLeft,
        Op::Shr => BinaryOp::ShiftRight,
    }
}

pub fn eval(op: Op, x: i64, y: i64) -> Option<i64> {
    Some(match op {
        Op::Add => x.wrapping_add(y),
        Op::Sub => x.wrapping_sub(y),
        Op::Mul => x.wrapping_mul(y),
        Op::Max => x.max(y),
        Op::Min => x.min(y),
        Op::And => x & y,
        Op::Or => x | y,
        Op::Xor => x ^ y,
        Op::Shl if (0..32).contains(&y) => x.wrapping_shl(u32::try_from(y).ok()?),
        Op::Shr if (0..32).contains(&y) => x.wrapping_shr(u32::try_from(y).ok()?),
        _ => return None,
    })
}
