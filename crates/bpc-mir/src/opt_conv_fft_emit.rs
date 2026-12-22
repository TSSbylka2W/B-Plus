use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr, MirVRegInfo};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

pub struct ConvEmitter {
    base: usize,
    ty: Ty,
    pub extra: Vec<MirVRegInfo>,
    pub instrs: Vec<MirInstr>,
}

impl ConvEmitter {
    pub fn new(base: usize, ty: Ty) -> Self {
        Self {
            base,
            ty,
            extra: Vec::new(),
            instrs: Vec::new(),
        }
    }

    fn temp(&mut self) -> MirVReg {
        let reg = MirVReg::new(self.base.saturating_add(self.extra.len()));
        self.extra.push(MirVRegInfo {
            ty: self.ty.clone(),
            unique: false,
            disjoint: false,
        });
        reg
    }

    fn binary(&mut self, op: BinaryOp, left: MirVReg, right: MirVReg) -> MirVReg {
        let dest = self.temp();
        self.instrs.push(MirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
        dest
    }

    fn binary_to(&mut self, dest: MirVReg, op: BinaryOp, left: MirVReg, right: MirVReg) {
        self.instrs.push(MirInstr::Binary {
            dest,
            op,
            left,
            right,
        });
    }

    fn constant(&mut self, bits: u64) -> MirVReg {
        let dest = self.temp();
        self.instrs.push(MirInstr::Const {
            dest,
            value: MirConst::Int(bits),
        });
        dest
    }

    fn product(&mut self, left: MirVReg, right: MirVReg) -> MirVReg {
        self.binary(BinaryOp::Multiply, left, right)
    }

    pub fn emit_conv(&mut self, a: &[MirVReg; 4], b: &[MirVReg; 4], outputs: &[MirVReg; 4]) {
        let e0 = self.binary(BinaryOp::Add, a[0], a[2]);
        let e1 = self.binary(BinaryOp::Subtract, a[0], a[2]);
        let o0 = self.binary(BinaryOp::Add, a[1], a[3]);
        let o1 = self.binary(BinaryOp::Subtract, a[1], a[3]);
        let fa0 = self.binary(BinaryOp::Add, e0, o0);
        let fa2 = self.binary(BinaryOp::Subtract, e0, o0);
        let f0 = self.binary(BinaryOp::Add, b[0], b[2]);
        let f1 = self.binary(BinaryOp::Subtract, b[0], b[2]);
        let g0 = self.binary(BinaryOp::Add, b[1], b[3]);
        let g1 = self.binary(BinaryOp::Subtract, b[1], b[3]);
        let fb0 = self.binary(BinaryOp::Add, f0, g0);
        let fb2 = self.binary(BinaryOp::Subtract, f0, g0);
        let p0 = self.product(fa0, fb0);
        let p2 = self.product(fa2, fb2);
        let m1 = self.product(e1, f1);
        let m2 = self.product(o1, g1);
        let ars = self.binary(BinaryOp::Add, e1, o1);
        let brs = self.binary(BinaryOp::Add, f1, g1);
        let m3 = self.product(ars, brs);
        let pr = self.binary(BinaryOp::Subtract, m1, m2);
        let partial = self.binary(BinaryOp::Subtract, m3, m1);
        let pi = self.binary(BinaryOp::Subtract, partial, m2);
        let doubled_real = self.binary(BinaryOp::Add, pr, pr);
        let doubled_imag = self.binary(BinaryOp::Add, pi, pi);
        let u0 = self.binary(BinaryOp::Add, p0, p2);
        let u1 = self.binary(BinaryOp::Subtract, p0, p2);
        let shift = self.constant(2);
        let s0 = self.binary(BinaryOp::Add, u0, doubled_real);
        self.binary_to(outputs[0], BinaryOp::ShiftRight, s0, shift);
        let s1 = self.binary(BinaryOp::Add, u1, doubled_imag);
        self.binary_to(outputs[1], BinaryOp::ShiftRight, s1, shift);
        let s2 = self.binary(BinaryOp::Subtract, u0, doubled_real);
        self.binary_to(outputs[2], BinaryOp::ShiftRight, s2, shift);
        let s3 = self.binary(BinaryOp::Subtract, u1, doubled_imag);
        self.binary_to(outputs[3], BinaryOp::ShiftRight, s3, shift);
    }
}
