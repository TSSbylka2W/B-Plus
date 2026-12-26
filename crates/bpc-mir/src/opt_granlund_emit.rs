use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr, MirVRegInfo};
use crate::opt_granlund::{DivisionPlan, OperandKind};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

pub struct Builder<'a> {
    pub out: &'a mut Vec<MirInstr>,
    pub extra: &'a mut Vec<MirVRegInfo>,
    pub base: usize,
}

fn int_ty(kind: IntKind) -> Ty {
    Ty::Int(kind)
}

impl Builder<'_> {
    fn reg(&mut self, ty: Ty) -> MirVReg {
        let reg = MirVReg::new(self.base.saturating_add(self.extra.len()));
        self.extra.push(MirVRegInfo {
            ty,
            unique: false,
            disjoint: false,
        });
        reg
    }

    fn constant(&mut self, value: u64, ty: Ty) -> MirVReg {
        let dest = self.reg(ty);
        self.out.push(MirInstr::Const {
            dest,
            value: MirConst::Int(value),
        });
        dest
    }

    fn u64_const(&mut self, value: u64) -> MirVReg {
        self.constant(value, int_ty(IntKind::U64))
    }

    fn i64_const(&mut self, value: u64) -> MirVReg {
        self.constant(value, int_ty(IntKind::I64))
    }

    fn binary(&mut self, op: BinaryOp, left: MirVReg, right: MirVReg, ty: Ty) -> MirVReg {
        let dest = self.reg(ty);
        self.out.push(MirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
        dest
    }

    fn u64_binary(&mut self, op: BinaryOp, left: MirVReg, right: MirVReg) -> MirVReg {
        self.binary(op, left, right, int_ty(IntKind::U64))
    }

    fn compare(&mut self, op: BinaryOp, left: MirVReg, right: MirVReg) -> MirVReg {
        let dest = self.reg(Ty::Bool);
        self.out.push(MirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
        dest
    }

    fn select(&mut self, condition: MirVReg, then_value: MirVReg, else_value: MirVReg) -> MirVReg {
        let dest = self.reg(int_ty(IntKind::U64));
        self.out.push(MirInstr::Select {
            dest,
            condition,
            then_value,
            else_value,
        });
        dest
    }
}

fn mul_high(builder: &mut Builder<'_>, x: MirVReg, multiplier: u64) -> MirVReg {
    let mask = builder.u64_const(0xFFFF_FFFF);
    let shift = builder.u64_const(32);
    let low_mask = multiplier & 0xFFFF_FFFF;
    let high_mask = multiplier >> 32;
    let xl = builder.u64_binary(BinaryOp::BitAnd, x, mask);
    let x_shifted = builder.u64_binary(BinaryOp::ShiftRight, x, shift);
    let xh = builder.u64_binary(BinaryOp::BitAnd, x_shifted, mask);
    let ml = builder.u64_const(low_mask);
    let mh = builder.u64_const(high_mask);
    let p0 = builder.u64_binary(BinaryOp::Multiply, xl, ml);
    let p1 = builder.u64_binary(BinaryOp::Multiply, xl, mh);
    let p2 = builder.u64_binary(BinaryOp::Multiply, xh, ml);
    let p3 = builder.u64_binary(BinaryOp::Multiply, xh, mh);
    let t0_shifted = builder.u64_binary(BinaryOp::ShiftRight, p0, shift);
    let t1 = builder.u64_binary(BinaryOp::BitAnd, t0_shifted, mask);
    let t2 = builder.u64_binary(BinaryOp::BitAnd, p1, mask);
    let t3 = builder.u64_binary(BinaryOp::BitAnd, p2, mask);
    let t12 = builder.u64_binary(BinaryOp::Add, t1, t2);
    let mid = builder.u64_binary(BinaryOp::Add, t12, t3);
    let h1_shifted = builder.u64_binary(BinaryOp::ShiftRight, p1, shift);
    let h1 = builder.u64_binary(BinaryOp::BitAnd, h1_shifted, mask);
    let h2_shifted = builder.u64_binary(BinaryOp::ShiftRight, p2, shift);
    let h2 = builder.u64_binary(BinaryOp::BitAnd, h2_shifted, mask);
    let h3 = builder.u64_binary(BinaryOp::ShiftRight, mid, shift);
    let h12 = builder.u64_binary(BinaryOp::Add, p3, h1);
    let h123 = builder.u64_binary(BinaryOp::Add, h12, h2);
    builder.u64_binary(BinaryOp::Add, h123, h3)
}

fn divide_unsigned(
    builder: &mut Builder<'_>,
    value: MirVReg,
    divisor: u64,
    plan: DivisionPlan,
    remainder: bool,
) -> MirVReg {
    match plan {
        DivisionPlan::Power { shift } => {
            if remainder {
                let mask = builder.u64_const(divisor - 1);
                builder.u64_binary(BinaryOp::BitAnd, value, mask)
            } else {
                let count = builder.u64_const(u64::from(shift));
                builder.u64_binary(BinaryOp::ShiftRight, value, count)
            }
        }
        DivisionPlan::Magic { magic, shift } => {
            let high = mul_high(builder, value, magic);
            let difference = builder.u64_binary(BinaryOp::Subtract, value, high);
            let one = builder.u64_const(1);
            let half = builder.u64_binary(BinaryOp::ShiftRight, difference, one);
            let adjusted = builder.u64_binary(BinaryOp::Add, half, high);
            let count = builder.u64_const(u64::from(shift));
            let quotient = builder.u64_binary(BinaryOp::ShiftRight, adjusted, count);
            if remainder {
                let d = builder.u64_const(divisor);
                let product = builder.u64_binary(BinaryOp::Multiply, quotient, d);
                builder.u64_binary(BinaryOp::Subtract, value, product)
            } else {
                quotient
            }
        }
        DivisionPlan::High { divisor } => {
            let d = builder.u64_const(divisor);
            let condition = builder.compare(BinaryOp::GreaterEqual, value, d);
            if remainder {
                let difference = builder.u64_binary(BinaryOp::Subtract, value, d);
                builder.select(condition, difference, value)
            } else {
                let one = builder.u64_const(1);
                let zero = builder.u64_const(0);
                builder.select(condition, one, zero)
            }
        }
    }
}

pub fn build_plan(
    builder: &mut Builder<'_>,
    dest: MirVReg,
    left: MirVReg,
    kind: OperandKind,
    divisor: u64,
    plan: DivisionPlan,
    remainder: bool,
) {
    match kind {
        OperandKind::Unsigned => {
            let raw = divide_unsigned(builder, left, divisor, plan, remainder);
            builder.out.push(MirInstr::Copy { dest, source: raw });
        }
        OperandKind::Signed => {
            let sign_count = builder.i64_const(63);
            let i64_ty = int_ty(IntKind::I64);
            let sign = builder.binary(BinaryOp::ShiftRight, left, sign_count, i64_ty.clone());
            let flipped = builder.binary(BinaryOp::BitXor, left, sign, i64_ty.clone());
            let magnitude = builder.binary(BinaryOp::Subtract, flipped, sign, int_ty(IntKind::U64));
            let raw = divide_unsigned(builder, magnitude, divisor, plan, remainder);
            let fixed = builder.binary(BinaryOp::BitXor, raw, sign, i64_ty.clone());
            let result = builder.binary(BinaryOp::Subtract, fixed, sign, i64_ty);
            builder.out.push(MirInstr::Copy {
                dest,
                source: result,
            });
        }
    }
}
