use super::verify_x64::{Inst, Width, X64Error};
use super::verify_x64_opcodes::decode_opcode;
use crate::x64::{AluOp, Cond, Shift};

pub struct Cursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    pub fn byte(&mut self) -> Result<u8, X64Error> {
        let value = *self.bytes.get(self.position).ok_or(X64Error::Truncated)?;
        self.position += 1;
        Ok(value)
    }

    pub fn signed32(&mut self) -> Result<i64, X64Error> {
        let bytes = self.take4()?;
        Ok(i64::from(i32::from_le_bytes(bytes)))
    }

    pub fn signed8(&mut self) -> Result<i64, X64Error> {
        Ok(i64::from(self.byte()?.cast_signed()))
    }

    fn take4(&mut self) -> Result<[u8; 4], X64Error> {
        let mut out = [0_u8; 4];
        for item in &mut out {
            *item = self.byte()?;
        }
        Ok(out)
    }

    pub fn unsigned32(&mut self) -> Result<u64, X64Error> {
        Ok(u64::from(u32::from_le_bytes(self.take4()?)))
    }

    pub fn unsigned64(&mut self) -> Result<u64, X64Error> {
        let low = self.unsigned32()?;
        let high = self.unsigned32()?;
        Ok(low | (high << 32))
    }

    fn done(&self) -> bool {
        self.position >= self.bytes.len()
    }
}

pub struct Rex {
    pub wide: bool,
    pub r: u8,
    pub b: u8,
}

pub fn decode_modrm(cur: &mut Cursor<'_>, rex: &Rex) -> Result<(u8, u8), X64Error> {
    let modrm = cur.byte()?;
    let mode = modrm >> 6;
    if mode != 3 {
        return Err(X64Error::UnsupportedMemory);
    }
    let reg = ((modrm >> 3) & 7) | (rex.r << 3);
    let rm = (modrm & 7) | (rex.b << 3);
    Ok((reg, rm))
}

pub fn width(rex: &Rex, prefix66: bool) -> Width {
    if rex.wide {
        Width::W64
    } else if prefix66 {
        Width::W16
    } else {
        Width::W32
    }
}

pub fn alu_from_opcode(value: u8) -> Option<AluOp> {
    match value {
        0x01 | 0x03 => Some(AluOp::Add),
        0x09 | 0x0B => Some(AluOp::Or),
        0x21 | 0x23 => Some(AluOp::And),
        0x29 | 0x2B => Some(AluOp::Subtract),
        0x31 | 0x33 => Some(AluOp::Xor),
        0x39 | 0x3B => Some(AluOp::Compare),
        _ => None,
    }
}

pub fn shift_from_digit(digit: u8) -> Option<Shift> {
    match digit & 7 {
        4 => Some(Shift::Left),
        5 => Some(Shift::RightLogical),
        7 => Some(Shift::RightArithmetic),
        _ => None,
    }
}

pub fn cond_from_code(code: u8) -> Result<Cond, X64Error> {
    match code & 15 {
        0 => Ok(Cond::Overflow),
        1 => Ok(Cond::NoOverflow),
        2 => Ok(Cond::Below),
        3 => Ok(Cond::AboveEqual),
        4 => Ok(Cond::Equal),
        5 => Ok(Cond::NotEqual),
        6 => Ok(Cond::BelowEqual),
        7 => Ok(Cond::Above),
        8 => Ok(Cond::Sign),
        9 => Ok(Cond::NotSign),
        10 => Ok(Cond::Parity),
        11 => Ok(Cond::NotParity),
        12 => Ok(Cond::Less),
        13 => Ok(Cond::GreaterEqual),
        14 => Ok(Cond::LessEqual),
        15 => Ok(Cond::Greater),
        _ => Err(X64Error::UnsupportedOpcode),
    }
}

fn decode_one(cur: &mut Cursor<'_>) -> Result<Inst, X64Error> {
    let mut prefix66 = false;
    let mut rex = Rex {
        wide: false,
        r: 0,
        b: 0,
    };
    loop {
        let opcode = cur.byte()?;
        if opcode == 0x66 {
            prefix66 = true;
            continue;
        }
        if (0x40..=0x4F).contains(&opcode) {
            rex = Rex {
                wide: opcode & 8 != 0,
                r: (opcode >> 2) & 1,
                b: opcode & 1,
            };
            continue;
        }
        return decode_opcode(cur, opcode, &rex, prefix66);
    }
}

pub fn decode(bytes: &[u8]) -> Result<Vec<Inst>, X64Error> {
    let mut cursor = Cursor::new(bytes);
    let mut instructions = Vec::new();
    while !cursor.done() {
        instructions.push(decode_one(&mut cursor)?);
    }
    Ok(instructions)
}
