use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr, MirVRegInfo};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;
use std::collections::HashMap;

const SPREAD2_MASKS: [(u32, u64); 5] = [
    (16, 0x0000_FFFF_0000_FFFF),
    (8, 0x00FF_00FF_00FF_00FF),
    (4, 0x0F0F_0F0F_0F0F_0F0F),
    (2, 0x3333_3333_3333_3333),
    (1, 0x5555_5555_5555_5555),
];

const SPREAD3_MASKS: [(u32, u64); 5] = [
    (32, 0x001F_0000_0000_FFFF),
    (16, 0x001F_0000_FF00_00FF),
    (8, 0x100F_00F0_0F00_F00F),
    (4, 0x10C3_0C30_C30C_30C3),
    (2, 0x1249_2492_4924_9249),
];

const SPREAD2_LIMIT: u64 = 0xFFFF_FFFF;

const SPREAD3_LIMIT: u64 = 0x1F_FFFF;

pub struct BitEmitter<'a> {
    pub out: &'a mut Vec<MirInstr>,
    pub extra: &'a mut Vec<MirVRegInfo>,
    pub base: usize,
    pub ty: Ty,
    pub constants: &'a mut HashMap<u64, MirVReg>,
}

impl BitEmitter<'_> {
    fn reg(&mut self) -> MirVReg {
        let reg = MirVReg::new(self.base.saturating_add(self.extra.len()));
        self.extra.push(MirVRegInfo {
            ty: self.ty.clone(),
            unique: false,
            disjoint: false,
        });
        reg
    }

    fn constant(&mut self, value: u64) -> MirVReg {
        if let Some(reg) = self.constants.get(&value) {
            return *reg;
        }
        let dest = self.reg();
        self.out.push(MirInstr::Const {
            dest,
            value: MirConst::Int(value),
        });
        self.constants.insert(value, dest);
        dest
    }

    fn binary(&mut self, op: BinaryOp, left: MirVReg, right: MirVReg) -> MirVReg {
        let dest = self.reg();
        self.out.push(MirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
        dest
    }

    fn spread(&mut self, mut value: MirVReg, masks: &[(u32, u64)]) -> MirVReg {
        for (shift, mask) in masks {
            let amount = self.constant(u64::from(*shift));
            let shifted = self.binary(BinaryOp::ShiftLeft, value, amount);
            let joined = self.binary(BinaryOp::BitOr, value, shifted);
            let masked = self.constant(*mask);
            value = self.binary(BinaryOp::BitAnd, joined, masked);
        }
        value
    }

    pub fn morton2(&mut self, coord_x: MirVReg, coord_y: MirVReg) -> MirVReg {
        let spread_x = self.spread(coord_x, &SPREAD2_MASKS);
        let spread_y = self.spread(coord_y, &SPREAD2_MASKS);
        let one = self.constant(1);
        let shifted = self.binary(BinaryOp::ShiftLeft, spread_y, one);
        self.binary(BinaryOp::BitOr, spread_x, shifted)
    }

    pub fn morton3(&mut self, coord_x: MirVReg, coord_y: MirVReg, coord_z: MirVReg) -> MirVReg {
        let spread_x = self.spread(coord_x, &SPREAD3_MASKS);
        let spread_y = self.spread(coord_y, &SPREAD3_MASKS);
        let spread_z = self.spread(coord_z, &SPREAD3_MASKS);
        let one = self.constant(1);
        let two = self.constant(2);
        let shifted_y = self.binary(BinaryOp::ShiftLeft, spread_y, one);
        let shifted_z = self.binary(BinaryOp::ShiftLeft, spread_z, two);
        let joined = self.binary(BinaryOp::BitOr, spread_x, shifted_y);
        self.binary(BinaryOp::BitOr, joined, shifted_z)
    }

    pub fn morton_linear(&mut self, index: MirVReg, bits: u32, dims: usize) -> MirVReg {
        let mask = self.constant((1_u64 << bits) - 1);
        let coord_x = self.binary(BinaryOp::BitAnd, index, mask);
        let shift_y = self.constant(u64::from(bits));
        let shifted_y = self.binary(BinaryOp::ShiftRight, index, shift_y);
        let coord_y = self.binary(BinaryOp::BitAnd, shifted_y, mask);
        if dims == 2 {
            return self.morton2(coord_x, coord_y);
        }
        let shift_z = self.constant(u64::from(bits.saturating_mul(2)));
        let shifted_z = self.binary(BinaryOp::ShiftRight, index, shift_z);
        let coord_z = self.binary(BinaryOp::BitAnd, shifted_z, mask);
        self.morton3(coord_x, coord_y, coord_z)
    }
}

pub fn spread2_swar(value: u64) -> u64 {
    let mut spread = value & SPREAD2_LIMIT;
    for (shift, mask) in SPREAD2_MASKS {
        spread = (spread | (spread << shift)) & mask;
    }
    spread
}

pub fn spread3_swar(value: u64) -> u64 {
    let mut spread = value & SPREAD3_LIMIT;
    for (shift, mask) in SPREAD3_MASKS {
        spread = (spread | (spread << shift)) & mask;
    }
    spread
}

pub fn linear_to_morton(linear: u64, bits: u32, dims: usize) -> u64 {
    let mask = (1_u64 << bits) - 1;
    let coord_x = linear & mask;
    let coord_y = (linear >> bits) & mask;
    if dims == 2 {
        return spread2_swar(coord_x) | (spread2_swar(coord_y) << 1);
    }
    let coord_z = (linear >> (bits.saturating_mul(2))) & mask;
    spread3_swar(coord_x) | (spread3_swar(coord_y) << 1) | (spread3_swar(coord_z) << 2)
}
