use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirVRegInfo};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};
use std::collections::HashMap;

const MAX_INSTRS: usize = 40_000;
const MAX_VREGS: usize = 8_000;
const MAX_REWRITES: usize = 8;

fn hensel_inverse(odd: u64) -> u64 {
    let mut inverse = odd;
    for _ in 0..6 {
        inverse = inverse.wrapping_mul(2_u64.wrapping_sub(odd.wrapping_mul(inverse)));
    }
    inverse
}

fn magic(d: u64) -> Option<(u64, u32)> {
    if d <= 1 || d > i64::MAX.cast_unsigned() || d & 1 == 0 {
        return None;
    }
    let ceil_log = 64 - (d - 1).leading_zeros();
    let shift = ceil_log.saturating_sub(1);
    let total = 64 + u64::from(shift);
    let numerator = 1_u128 << total;
    let remainder = u64::try_from(numerator % u128::from(d)).ok()?;
    let inverse = hensel_inverse(d);
    let multiplier = inverse.wrapping_mul(remainder).wrapping_neg();
    if u128::from(multiplier) != numerator / u128::from(d) {
        return None;
    }
    Some((multiplier, shift))
}

struct Builder<'a> {
    out: &'a mut Vec<MirInstr>,
    extra: &'a mut Vec<MirVRegInfo>,
    base: usize,
    ty: Ty,
}

impl Builder<'_> {
    fn reg(&mut self) -> MirVReg {
        let reg = MirVReg::new(self.base.saturating_add(self.extra.len()));
        self.extra.push(MirVRegInfo {
            ty: self.ty.clone(),
            unique: false,
            disjoint: false,
        });
        reg
    }

    fn bool_reg(&mut self) -> MirVReg {
        let reg = MirVReg::new(self.base.saturating_add(self.extra.len()));
        self.extra.push(MirVRegInfo {
            ty: Ty::Bool,
            unique: false,
            disjoint: false,
        });
        reg
    }

    fn constant(&mut self, value: u64) -> MirVReg {
        let dest = self.reg();
        self.out.push(MirInstr::Const {
            dest,
            value: MirConst::Int(value),
        });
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

    fn compare(&mut self, op: BinaryOp, left: MirVReg, right: MirVReg) -> MirVReg {
        let dest = self.bool_reg();
        self.out.push(MirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
        dest
    }
}

fn mul_high(builder: &mut Builder<'_>, x: MirVReg, multiplier: u64) -> MirVReg {
    let mask = builder.constant(0xFFFF_FFFF);
    let shift = builder.constant(32);
    let low_mask = multiplier & 0xFFFF_FFFF;
    let high_mask = multiplier >> 32;
    let xl = builder.binary(BinaryOp::BitAnd, x, mask);
    let x_shifted = builder.binary(BinaryOp::ShiftRight, x, shift);
    let xh = builder.binary(BinaryOp::BitAnd, x_shifted, mask);
    let ml = builder.constant(low_mask);
    let mh = builder.constant(high_mask);
    let p0 = builder.binary(BinaryOp::Multiply, xl, ml);
    let p1 = builder.binary(BinaryOp::Multiply, xl, mh);
    let p2 = builder.binary(BinaryOp::Multiply, xh, ml);
    let p3 = builder.binary(BinaryOp::Multiply, xh, mh);
    let t0_shifted = builder.binary(BinaryOp::ShiftRight, p0, shift);
    let t1 = builder.binary(BinaryOp::BitAnd, t0_shifted, mask);
    let t2 = builder.binary(BinaryOp::BitAnd, p1, mask);
    let t3 = builder.binary(BinaryOp::BitAnd, p2, mask);
    let t12 = builder.binary(BinaryOp::Add, t1, t2);
    let mid = builder.binary(BinaryOp::Add, t12, t3);
    let h1_shifted = builder.binary(BinaryOp::ShiftRight, p1, shift);
    let h1 = builder.binary(BinaryOp::BitAnd, h1_shifted, mask);
    let h2_shifted = builder.binary(BinaryOp::ShiftRight, p2, shift);
    let h2 = builder.binary(BinaryOp::BitAnd, h2_shifted, mask);
    let h3 = builder.binary(BinaryOp::ShiftRight, mid, shift);
    let h12 = builder.binary(BinaryOp::Add, p3, h1);
    let h123 = builder.binary(BinaryOp::Add, h12, h2);
    builder.binary(BinaryOp::Add, h123, h3)
}

fn fix_sign(builder: &mut Builder<'_>, value: MirVReg, sign: MirVReg) -> MirVReg {
    let flipped = builder.binary(BinaryOp::BitXor, value, sign);
    builder.binary(BinaryOp::Subtract, flipped, sign)
}

fn build_plan(
    instr: &MirInstr,
    constants: &HashMap<MirVReg, u64>,
    builder: &mut Builder<'_>,
) -> Option<()> {
    let MirInstr::Binary {
        dest,
        op,
        left,
        right,
    } = instr
    else {
        return None;
    };
    if !matches!(op, BinaryOp::Divide | BinaryOp::Remainder) {
        return None;
    }
    let divisor = *constants.get(right)?;
    let (multiplier, shift) = magic(divisor)?;
    let sign_shift = builder.constant(63);
    let sign = builder.binary(BinaryOp::ShiftRight, *left, sign_shift);
    let flipped = builder.binary(BinaryOp::BitXor, *left, sign);
    let magnitude = builder.binary(BinaryOp::Subtract, flipped, sign);
    let high = mul_high(builder, magnitude, multiplier);
    let q0 = if shift == 0 {
        high
    } else {
        let s = builder.constant(u64::from(shift));
        builder.binary(BinaryOp::ShiftRight, high, s)
    };
    let d = builder.constant(divisor);
    let product = builder.binary(BinaryOp::Multiply, q0, d);
    let rem0 = builder.binary(BinaryOp::Subtract, magnitude, product);
    let condition = builder.compare(BinaryOp::GreaterEqual, rem0, d);
    let selected = builder.reg();
    if *op == BinaryOp::Divide {
        let one = builder.constant(1);
        let q1 = builder.binary(BinaryOp::Add, q0, one);
        builder.out.push(MirInstr::Select {
            dest: selected,
            condition,
            then_value: q1,
            else_value: q0,
        });
    } else {
        let rem1 = builder.binary(BinaryOp::Subtract, rem0, d);
        builder.out.push(MirInstr::Select {
            dest: selected,
            condition,
            then_value: rem1,
            else_value: rem0,
        });
    }
    let fixed = fix_sign(builder, selected, sign);
    builder.out.push(MirInstr::Copy {
        dest: *dest,
        source: fixed,
    });
    Some(())
}

fn is_u64_type(types: &[Ty], reg: MirVReg) -> bool {
    matches!(types.get(reg.index()), Some(Ty::Int(IntKind::U64)))
}

pub fn reduce_hensel(function: &mut MirFunction) -> bool {
    let instr_count: usize = function.blocks.iter().map(|block| block.instrs.len()).sum();
    if instr_count > MAX_INSTRS || function.vregs.len() > MAX_VREGS {
        return false;
    }
    let types: Vec<Ty> = function.vregs.iter().map(|info| info.ty.clone()).collect();
    let base = function.vregs.len();
    let mut extra: Vec<MirVRegInfo> = Vec::new();
    let mut rewrites = 0_usize;
    for block in &mut function.blocks {
        if rewrites >= MAX_REWRITES {
            break;
        }
        let old = std::mem::take(&mut block.instrs);
        let mut constants: HashMap<MirVReg, u64> = HashMap::new();
        let mut kept = Vec::with_capacity(old.len());
        for instr in old {
            if rewrites < MAX_REWRITES {
                let eligible = match &instr {
                    MirInstr::Binary {
                        dest,
                        op: BinaryOp::Divide | BinaryOp::Remainder,
                        left,
                        right,
                    } => {
                        is_u64_type(&types, *dest)
                            && is_u64_type(&types, *left)
                            && is_u64_type(&types, *right)
                            && constants.get(right).is_some_and(|d| {
                                *d > 1 && *d <= i64::MAX.cast_unsigned() && *d & 1 == 1
                            })
                    }
                    _ => false,
                };
                if eligible {
                    let mut replacement = Vec::new();
                    let mut builder = Builder {
                        out: &mut replacement,
                        extra: &mut extra,
                        base,
                        ty: Ty::Int(IntKind::U64),
                    };
                    if build_plan(&instr, &constants, &mut builder).is_some() {
                        kept.extend(replacement);
                        rewrites = rewrites.saturating_add(1);
                        continue;
                    }
                }
            }
            if let Some(dest) = crate::opt::defined_vreg(&instr) {
                constants.remove(&dest);
            }
            if let MirInstr::Const {
                dest,
                value: MirConst::Int(bits),
            } = &instr
            {
                constants.insert(*dest, *bits);
            }
            kept.push(instr);
        }
        block.instrs = kept;
    }
    function.vregs.extend(extra);
    rewrites > 0
}
