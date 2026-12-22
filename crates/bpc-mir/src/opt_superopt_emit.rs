use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr, MirVRegInfo};
use crate::opt_sat::SatExpr;
use bpc_parser::ast::UnaryOp;
use bpc_typecheck::Ty;

struct Emitter {
    base: usize,
    ty: Ty,
    instrs: Vec<MirInstr>,
    extra: Vec<MirVRegInfo>,
}

impl Emitter {
    fn temp(&mut self) -> MirVReg {
        let reg = MirVReg::new(self.base.saturating_add(self.extra.len()));
        self.extra.push(MirVRegInfo {
            ty: self.ty.clone(),
            unique: false,
            disjoint: false,
        });
        reg
    }

    fn node(&mut self, expr: &SatExpr, leaves: &[MirVReg]) -> Option<MirVReg> {
        match expr {
            SatExpr::Var(index) => leaves.get(usize::from(*index)).copied(),
            SatExpr::Const(value) => {
                let dest = self.temp();
                let bits = if *value { u64::MAX } else { 0 };
                self.instrs.push(MirInstr::Const {
                    dest,
                    value: MirConst::Int(bits),
                });
                Some(dest)
            }
            SatExpr::Not(inner) => {
                let operand = self.node(inner, leaves)?;
                let dest = self.temp();
                self.instrs.push(MirInstr::Unary {
                    dest,
                    op: UnaryOp::BitNot,
                    operand,
                });
                Some(dest)
            }
            SatExpr::Binary(op, left, right) => {
                let left = self.node(left, leaves)?;
                let right = self.node(right, leaves)?;
                let dest = self.temp();
                self.instrs.push(MirInstr::Binary {
                    dest,
                    op: *op,
                    left,
                    right,
                });
                Some(dest)
            }
        }
    }

    fn emit_into_dest(&mut self, expr: &SatExpr, dest: MirVReg, leaves: &[MirVReg]) -> Option<()> {
        match expr {
            SatExpr::Var(index) => {
                let source = *leaves.get(usize::from(*index))?;
                self.instrs.push(MirInstr::Copy { dest, source });
            }
            SatExpr::Const(value) => {
                let bits = if *value { u64::MAX } else { 0 };
                self.instrs.push(MirInstr::Const {
                    dest,
                    value: MirConst::Int(bits),
                });
            }
            SatExpr::Not(inner) => {
                let operand = self.node(inner, leaves)?;
                self.instrs.push(MirInstr::Unary {
                    dest,
                    op: UnaryOp::BitNot,
                    operand,
                });
            }
            SatExpr::Binary(op, left, right) => {
                let left = self.node(left, leaves)?;
                let right = self.node(right, leaves)?;
                self.instrs.push(MirInstr::Binary {
                    dest,
                    op: *op,
                    left,
                    right,
                });
            }
        }
        Some(())
    }
}

pub fn emit_candidate(
    expr: &SatExpr,
    root: MirVReg,
    leaves: &[MirVReg],
    ty: Ty,
    base: usize,
) -> Option<(Vec<MirInstr>, Vec<MirVRegInfo>)> {
    let mut emitter = Emitter {
        base,
        ty,
        instrs: Vec::new(),
        extra: Vec::new(),
    };
    emitter.emit_into_dest(expr, root, leaves)?;
    Some((emitter.instrs, emitter.extra))
}
