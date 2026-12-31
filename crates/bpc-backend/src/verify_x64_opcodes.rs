use super::verify_x64::{Inst, UnaryOp, Width, X64Error};
use super::verify_x64_decode::{
    Cursor, Rex, alu_from_opcode, cond_from_code, decode_modrm, shift_from_digit, width,
};
use crate::x64::AluOp;

fn decode_group3(
    cur: &mut Cursor<'_>,
    opcode: u8,
    rex: &Rex,
    prefix66: bool,
) -> Result<Inst, X64Error> {
    let (reg, rm) = decode_modrm(cur, rex)?;
    let digit = reg & 7;
    let size = width(rex, prefix66);
    if opcode == 0xFF {
        let op = match digit {
            0 => UnaryOp::Inc,
            1 => UnaryOp::Dec,
            _ => return Err(X64Error::UnsupportedOpcode),
        };
        return Ok(Inst::Unary {
            op,
            dest: rm,
            width: size,
        });
    }
    if digit == 0 {
        let imm = cur.signed32()?;
        return Ok(Inst::TestImm {
            dest: rm,
            imm,
            width: size,
        });
    }
    let op = match digit {
        2 => UnaryOp::Not,
        3 => UnaryOp::Neg,
        4 => UnaryOp::Mul,
        6 => UnaryOp::Div,
        7 => UnaryOp::Idiv,
        _ => return Err(X64Error::UnsupportedOpcode),
    };
    Ok(Inst::Unary {
        op,
        dest: rm,
        width: size,
    })
}

fn decode_two_byte(
    cur: &mut Cursor<'_>,
    rex: &Rex,
    prefix66: bool,
) -> Result<Inst, X64Error> {
    let second = cur.byte()?;
    if (0x40..=0x4F).contains(&second) {
        let (reg, rm) = decode_modrm(cur, rex)?;
        return Ok(Inst::Cmov {
            cond: cond_from_code(second)?,
            dest: reg,
            src: rm,
            width: width(rex, prefix66),
        });
    }
    if (0x90..=0x9F).contains(&second) {
        let (reg, rm) = decode_modrm(cur, rex)?;
        if reg & 7 != 0 {
            return Err(X64Error::BadModRm);
        }
        return Ok(Inst::Setcc {
            cond: cond_from_code(second)?,
            dest: rm,
        });
    }
    match second {
        0xAF => {
            let (reg, rm) = decode_modrm(cur, rex)?;
            Ok(Inst::Imul {
                dest: reg,
                src: rm,
                width: width(rex, prefix66),
            })
        }
        0xB6 | 0xB7 | 0xBE | 0xBF => {
            let (reg, rm) = decode_modrm(cur, rex)?;
            let source = if second == 0xB6 || second == 0xBE {
                Width::W8
            } else {
                Width::W16
            };
            let target = width(rex, prefix66);
            if second == 0xB6 || second == 0xB7 {
                Ok(Inst::Movzx {
                    dest: reg,
                    src: rm,
                    source,
                    target,
                })
            } else {
                Ok(Inst::Movsx {
                    dest: reg,
                    src: rm,
                    source,
                    target,
                })
            }
        }
        0x0B => Ok(Inst::Ud2),
        _ => Err(X64Error::UnsupportedOpcode),
    }
}

impl AluOp {
    fn from_digit(digit: u8) -> Result<Self, X64Error> {
        match digit {
            0 => Ok(Self::Add),
            1 => Ok(Self::Or),
            4 => Ok(Self::And),
            5 => Ok(Self::Subtract),
            6 => Ok(Self::Xor),
            7 => Ok(Self::Compare),
            _ => Err(X64Error::UnsupportedOpcode),
        }
    }
}

fn decode_mov_imm(
    cur: &mut Cursor<'_>,
    opcode: u8,
    rex: &Rex,
    prefix66: bool,
) -> Result<Inst, X64Error> {
    if opcode == 0xC7 {
        let (reg, rm) = decode_modrm(cur, rex)?;
        if reg & 7 != 0 {
            return Err(X64Error::UnsupportedOpcode);
        }
        let imm = cur.signed32()?;
        return Ok(Inst::MovImm {
            dest: rm,
            value: imm.cast_unsigned(),
            width: width(rex, prefix66),
        });
    }
    let dest = (opcode & 7) | (rex.b << 3);
    if rex.wide {
        Ok(Inst::MovImm {
            dest,
            value: cur.unsigned64()?,
            width: Width::W64,
        })
    } else {
        Ok(Inst::MovImm {
            dest,
            value: cur.unsigned32()?,
            width: if prefix66 { Width::W16 } else { Width::W32 },
        })
    }
}

fn decode_shift(
    cur: &mut Cursor<'_>,
    opcode: u8,
    rex: &Rex,
    prefix66: bool,
) -> Result<Inst, X64Error> {
    let (reg, rm) = decode_modrm(cur, rex)?;
    let Some(shift) = shift_from_digit(reg) else {
        return Err(X64Error::UnsupportedOpcode);
    };
    if opcode == 0xC1 {
        Ok(Inst::ShiftImm {
            shift,
            dest: rm,
            count: cur.byte()?,
            width: width(rex, prefix66),
        })
    } else {
        Ok(Inst::ShiftCl {
            shift,
            dest: rm,
            width: width(rex, prefix66),
        })
    }
}

pub fn decode_opcode(
    cur: &mut Cursor<'_>,
    opcode: u8,
    rex: &Rex,
    prefix66: bool,
) -> Result<Inst, X64Error> {
    if let Some(op) = alu_from_opcode(opcode) {
        let (reg, rm) = decode_modrm(cur, rex)?;
        let (dest, src) = if opcode & 2 == 0 {
            (rm, reg)
        } else {
            (reg, rm)
        };
        return Ok(Inst::Alu {
            op,
            dest,
            src,
            width: width(rex, prefix66),
        });
    }
    match opcode {
        0x89 | 0x8B => {
            let (reg, rm) = decode_modrm(cur, rex)?;
            let (dest, src) = if opcode == 0x89 { (rm, reg) } else { (reg, rm) };
            Ok(Inst::Mov {
                dest,
                src,
                width: width(rex, prefix66),
            })
        }
        0x80 | 0x81 => {
            let (reg, rm) = decode_modrm(cur, rex)?;
            let op = AluOp::from_digit(reg & 7)?;
            let imm = if opcode == 0x80 {
                cur.signed8()?
            } else {
                cur.signed32()?
            };
            Ok(Inst::AluImm {
                op,
                dest: rm,
                imm,
                width: if opcode == 0x80 {
                    Width::W8
                } else {
                    width(rex, prefix66)
                },
            })
        }
        0xC7 | 0xB8..=0xBF => decode_mov_imm(cur, opcode, rex, prefix66),
        0xC1 | 0xD3 => decode_shift(cur, opcode, rex, prefix66),
        0xF7 | 0xFF => decode_group3(cur, opcode, rex, prefix66),
        0x50..=0x57 => Ok(Inst::Push((opcode & 7) | (rex.b << 3))),
        0x58..=0x5F => Ok(Inst::Pop((opcode & 7) | (rex.b << 3))),
        0xC3 => Ok(Inst::Ret),
        0xC9 => Ok(Inst::Leave),
        0x90 if rex.b == 0 => Ok(Inst::Nop),
        0x99 if rex.wide => Ok(Inst::Cqo),
        0x63 => {
            let (reg, rm) = decode_modrm(cur, rex)?;
            Ok(Inst::Movsx {
                dest: reg,
                src: rm,
                source: Width::W32,
                target: Width::W64,
            })
        }
        0x85 => {
            let (reg, rm) = decode_modrm(cur, rex)?;
            Ok(Inst::Test {
                left: rm,
                right: reg,
                width: width(rex, prefix66),
            })
        }
        0x0F => decode_two_byte(cur, rex, prefix66),
        _ => Err(X64Error::UnsupportedOpcode),
    }
}
