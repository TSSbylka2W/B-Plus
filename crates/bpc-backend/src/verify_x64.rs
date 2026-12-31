use crate::x64::{AluOp, Cond, Shift};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum X64Error {
    Truncated,
    UnsupportedOpcode,
    UnsupportedMemory,
    BadModRm,
    UnsupportedControlFlow,
    MissingOperand,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Width {
    W8,
    W16,
    W32,
    W64,
}

impl Width {
    pub const fn bits(self) -> usize {
        match self {
            Self::W8 => 8,
            Self::W16 => 16,
            Self::W32 => 32,
            Self::W64 => 64,
        }
    }

    pub const fn mask(self) -> u64 {
        match self {
            Self::W64 => u64::MAX,
            Self::W32 => 0xFFFF_FFFF,
            Self::W16 => 0xFFFF,
            Self::W8 => 0xFF,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnaryOp {
    Not,
    Neg,
    Inc,
    Dec,
    Mul,
    Div,
    Idiv,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Inst {
    Alu {
        op: AluOp,
        dest: u8,
        src: u8,
        width: Width,
    },
    AluImm {
        op: AluOp,
        dest: u8,
        imm: i64,
        width: Width,
    },
    Mov {
        dest: u8,
        src: u8,
        width: Width,
    },
    MovImm {
        dest: u8,
        value: u64,
        width: Width,
    },
    Imul {
        dest: u8,
        src: u8,
        width: Width,
    },
    ShiftImm {
        shift: Shift,
        dest: u8,
        count: u8,
        width: Width,
    },
    ShiftCl {
        shift: Shift,
        dest: u8,
        width: Width,
    },
    Unary {
        op: UnaryOp,
        dest: u8,
        width: Width,
    },
    Test {
        left: u8,
        right: u8,
        width: Width,
    },
    TestImm {
        dest: u8,
        imm: i64,
        width: Width,
    },
    Setcc {
        cond: Cond,
        dest: u8,
    },
    Cmov {
        cond: Cond,
        dest: u8,
        src: u8,
        width: Width,
    },
    Movzx {
        dest: u8,
        src: u8,
        source: Width,
        target: Width,
    },
    Movsx {
        dest: u8,
        src: u8,
        source: Width,
        target: Width,
    },
    Cqo,
    Push(u8),
    Pop(u8),
    Ret,
    Leave,
    Nop,
    Ud2,
}
