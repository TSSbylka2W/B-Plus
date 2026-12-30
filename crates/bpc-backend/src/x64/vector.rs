use super::asm::Assembler;
use super::reg::{Mem, Reg};
use super::sse::Xmm;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VectorOp {
    Add,
    Subtract,
    Xor,
    And,
    Or,
    SaturatingAdd,
    SaturatingSubtract,
    FloatAdd,
    FloatSubtract,
    FloatMultiply,
    FloatDivide,
}

impl VectorOp {
    pub fn sse_opcode(self, element_bytes: u8) -> u8 {
        match self {
            Self::Add => match element_bytes {
                1 => 0xFC,
                2 => 0xFD,
                4 => 0xFE,
                _ => 0xD4,
            },
            Self::Subtract => match element_bytes {
                1 => 0xF8,
                2 => 0xF9,
                4 => 0xFA,
                _ => 0xFB,
            },
            Self::Xor => 0xEF,
            Self::And => 0xDB,
            Self::Or => 0xEB,
            Self::SaturatingAdd => 0xDC,
            Self::SaturatingSubtract => 0xD8,
            Self::FloatAdd => 0x58,
            Self::FloatSubtract => 0x5C,
            Self::FloatMultiply => 0x59,
            Self::FloatDivide => 0x5E,
        }
    }

    pub fn sse_prefix_66(self, element_bytes: u8) -> bool {
        match self {
            Self::FloatAdd | Self::FloatSubtract | Self::FloatMultiply | Self::FloatDivide => {
                element_bytes == 8
            }
            _ => true,
        }
    }

    pub fn vex_pp(self, element_bytes: u8) -> u8 {
        u8::from(self.sse_prefix_66(element_bytes))
    }
}
mod vector_part1;
