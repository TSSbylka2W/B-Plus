#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cond {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Below,
    BelowEqual,
    Above,
    AboveEqual,
    NotSign,
    Sign,
    Overflow,
    NoOverflow,
    Parity,
    NotParity,
}

impl Cond {
    pub const fn invert(self) -> Option<Self> {
        match self {
            Self::Equal => Some(Self::NotEqual),
            Self::NotEqual => Some(Self::Equal),
            Self::Less => Some(Self::GreaterEqual),
            Self::LessEqual => Some(Self::Greater),
            Self::Greater => Some(Self::LessEqual),
            Self::GreaterEqual => Some(Self::Less),
            Self::Below => Some(Self::AboveEqual),
            Self::BelowEqual => Some(Self::Above),
            Self::Above => Some(Self::BelowEqual),
            Self::AboveEqual => Some(Self::Below),
            Self::Parity => Some(Self::NotParity),
            Self::NotParity => Some(Self::Parity),
            Self::NotSign => Some(Self::Sign),
            Self::Sign => Some(Self::NotSign),
            Self::Overflow => Some(Self::NoOverflow),
            Self::NoOverflow => Some(Self::Overflow),
        }
    }

    pub const fn code(self) -> u8 {
        match self {
            Self::Equal => 4,
            Self::NotEqual => 5,
            Self::Less => 12,
            Self::GreaterEqual => 13,
            Self::LessEqual => 14,
            Self::Greater => 15,
            Self::Below => 2,
            Self::BelowEqual => 6,
            Self::Above => 7,
            Self::AboveEqual => 3,
            Self::NotSign => 9,
            Self::Sign => 8,
            Self::Overflow => 0,
            Self::NoOverflow => 1,
            Self::Parity => 10,
            Self::NotParity => 11,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AluOp {
    Add,
    Subtract,
    And,
    Or,
    Xor,
    Compare,
}

impl AluOp {
    pub const fn opcode(self) -> u8 {
        match self {
            Self::Add => 0x01,
            Self::Or => 0x09,
            Self::And => 0x21,
            Self::Subtract => 0x29,
            Self::Xor => 0x31,
            Self::Compare => 0x39,
        }
    }

    pub const fn digit(self) -> u8 {
        match self {
            Self::Add => 0,
            Self::Or => 1,
            Self::And => 4,
            Self::Subtract => 5,
            Self::Xor => 6,
            Self::Compare => 7,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FloatOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Compare,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shift {
    Left,
    RightLogical,
    RightArithmetic,
}

impl Shift {
    pub const fn digit(self) -> u8 {
        match self {
            Self::Left => 4,
            Self::RightLogical => 5,
            Self::RightArithmetic => 7,
        }
    }
}
