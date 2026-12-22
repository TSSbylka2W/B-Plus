use crate::ids::MirVReg;
use crate::ir::{MirInstr, MirVRegInfo};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::Ty;

pub struct BilinearEmitter {
    base: usize,
    ty: Ty,
    pub extra: Vec<MirVRegInfo>,
    pub instrs: Vec<MirInstr>,
}

impl BilinearEmitter {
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

    pub fn emit_strassen(
        &mut self,
        a: &[[MirVReg; 2]; 2],
        b: &[[MirVReg; 2]; 2],
        outputs: &[MirVReg; 4],
    ) {
        let a00 = a[0][0];
        let a01 = a[0][1];
        let a10 = a[1][0];
        let a11 = a[1][1];
        let b00 = b[0][0];
        let b01 = b[0][1];
        let b10 = b[1][0];
        let b11 = b[1][1];
        let s1 = self.binary(BinaryOp::Add, a00, a11);
        let s2 = self.binary(BinaryOp::Add, b00, b11);
        let m1 = self.product(s1, s2);
        let s3 = self.binary(BinaryOp::Add, a10, a11);
        let m2 = self.product(s3, b00);
        let s4 = self.binary(BinaryOp::Subtract, b01, b11);
        let m3 = self.product(a00, s4);
        let s5 = self.binary(BinaryOp::Subtract, b10, b00);
        let m4 = self.product(a11, s5);
        let s6 = self.binary(BinaryOp::Add, a00, a01);
        let m5 = self.product(s6, b11);
        let s7 = self.binary(BinaryOp::Subtract, a10, a00);
        let s8 = self.binary(BinaryOp::Add, b00, b01);
        let m6 = self.product(s7, s8);
        let s9 = self.binary(BinaryOp::Subtract, a01, a11);
        let s10 = self.binary(BinaryOp::Add, b10, b11);
        let m7 = self.product(s9, s10);
        let c00 = self.binary(BinaryOp::Add, m1, m4);
        let c00 = self.binary(BinaryOp::Subtract, c00, m5);
        self.binary_to(outputs[0], BinaryOp::Add, c00, m7);
        self.binary_to(outputs[1], BinaryOp::Add, m3, m5);
        self.binary_to(outputs[2], BinaryOp::Add, m2, m4);
        let c11 = self.binary(BinaryOp::Subtract, m1, m2);
        let c11 = self.binary(BinaryOp::Add, c11, m3);
        self.binary_to(outputs[3], BinaryOp::Add, c11, m6);
    }

    fn product(&mut self, left: MirVReg, right: MirVReg) -> MirVReg {
        self.binary(BinaryOp::Multiply, left, right)
    }
}
