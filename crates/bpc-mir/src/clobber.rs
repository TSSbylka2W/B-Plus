use crate::ir::MirInstr;
use bpc_parser::ast::BinaryOp;

const RAX: u16 = 1 << 0;
const RCX: u16 = 1 << 1;
const RDX: u16 = 1 << 2;
const RSI: u16 = 1 << 6;
const RDI: u16 = 1 << 7;
const R8: u16 = 1 << 8;
const R9: u16 = 1 << 9;
const R10: u16 = 1 << 10;
const R11: u16 = 1 << 11;

const DIVISION: u16 = RAX | RCX | RDX | R10 | R11;
const CALLER_SAVED: u16 = RAX | RCX | RDX | RSI | RDI | R8 | R9 | R10 | R11;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ClobberMask {
    bits: u16,
}

impl ClobberMask {
    pub const fn none() -> Self {
        Self { bits: 0 }
    }

    pub const fn from_bits(bits: u16) -> Self {
        Self { bits }
    }

    pub const fn bits(self) -> u16 {
        self.bits
    }

    pub const fn contains(self, code: u8) -> bool {
        code < 16 && (self.bits >> code) & 1 != 0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self {
            bits: self.bits | other.bits,
        }
    }

    pub const fn is_empty(self) -> bool {
        self.bits == 0
    }

    pub const fn intersect_codes(self, codes: u16) -> u16 {
        self.bits & codes
    }
}

impl MirInstr {
    pub const fn clobbered_regs(&self) -> ClobberMask {
        let bits = match self {
            Self::Binary { op, .. } => match op {
                BinaryOp::Divide | BinaryOp::Remainder => DIVISION,
                BinaryOp::ShiftLeft | BinaryOp::ShiftRight => RCX,
                _ => 0,
            },
            Self::MulHigh { .. } => DIVISION,
            Self::Call { .. } | Self::ReadEvent { .. } => CALLER_SAVED,
            _ => 0,
        };
        ClobberMask::from_bits(bits)
    }
}

pub const fn caller_saved_mask() -> ClobberMask {
    ClobberMask::from_bits(CALLER_SAVED)
}

pub const fn division_mask() -> ClobberMask {
    ClobberMask::from_bits(DIVISION)
}
