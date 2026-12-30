use crate::error::BackendError;
use crate::ptx::emit_arith::{int_suffix, is_signed_ty};
use crate::ptx::types::is_64;
use crate::ptx::uni::Uni;
use crate::ptx::uni_cast::{convert_value, mov_suffix};
use crate::ptx::uni_prep::emit_narrow_normalize;
use bpc_mir::MirVReg;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
use std::fmt::Write;

impl Uni<'_> {
    pub fn emit_copy(&mut self, dest: MirVReg, source: MirVReg) -> Result<(), BackendError> {
        let dst_ty = self.vty(dest);
        let src_ty = self.vty(source);
        if matches!(dst_ty, Ty::Void) || matches!(src_ty, Ty::Void) {
            return Ok(());
        }
        if dst_ty.is_vector() || src_ty.is_vector() {
            return Ok(());
        }
        let dst_reg = self.reg_of(dest);
        let src_reg = self.reg_of(source);
        convert_value(&mut self.out, &dst_ty, &dst_reg, &src_ty, &src_reg)
    }

    pub fn emit_binary(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
    ) -> Result<(), BackendError> {
        let ty = self.vty(dest);
        let left_ty = self.vty(left);
        let right_ty = self.vty(right);
        let target = self.reg_of(dest);
        let lhs = self.reg_of(left);
        let rhs = self.reg_of(right);
        if let Some(plan) = self.fma.op(dest)
            && matches!(ty, Ty::F32 | Ty::F64)
        {
            let suffix = if matches!(ty, Ty::F32) { "f32" } else { "f64" };
            let mut first = self.reg_of(MirVReg::new(plan.a));
            let second = self.reg_of(MirVReg::new(plan.b));
            let mut third = self.reg_of(MirVReg::new(plan.c));
            if plan.neg_a {
                let temp = if matches!(ty, Ty::F32) {
                    self.new_f()
                } else {
                    self.new_fd()
                };
                let _ = writeln!(self.out, "    neg.{suffix} {temp}, {first};");
                first = temp;
            }
            if plan.neg_c {
                let temp = if matches!(ty, Ty::F32) {
                    self.new_f()
                } else {
                    self.new_fd()
                };
                let _ = writeln!(self.out, "    neg.{suffix} {temp}, {third};");
                third = temp;
            }
            let _ = writeln!(
                self.out,
                "    fma.rn.{suffix} {target}, {first}, {second}, {third};"
            );
            return Ok(());
        }
        if is_compare(op) {
            return self.emit_compare(&ty, &left_ty, &target, &lhs, &rhs, op);
        }
        if matches!(ty, Ty::Bool) || (op == BinaryOp::LogicalAnd || op == BinaryOp::LogicalOr) {
            let opcode = if op == BinaryOp::LogicalAnd {
                "and.b32"
            } else {
                "or.b32"
            };
            let _ = writeln!(self.out, "    {opcode} {target}, {lhs}, {rhs};");
            return Ok(());
        }
        let (rhs_fixed, rhs) =
            if matches!(op, BinaryOp::ShiftLeft | BinaryOp::ShiftRight) && is_64(&right_ty) {
                let trunc = self.new_r();
                let _ = writeln!(self.out, "    cvt.u32.u64 {trunc}, {rhs};");
                (true, trunc)
            } else {
                (false, rhs)
            };
        let line = crate::ptx::emit_arith::arithmetic_line(
            op,
            &ty,
            &target,
            &lhs,
            &rhs,
            &self.function.name,
        )?;
        let _ = writeln!(self.out, "    {line}");
        let _ = rhs_fixed;
        if !matches!(ty, Ty::F32 | Ty::F64 | Ty::Bool) {
            emit_narrow_normalize(&mut self.out, &ty, &target);
        }
        Ok(())
    }

    pub fn emit_mul_high(
        &mut self,
        dest: MirVReg,
        left: MirVReg,
        right: MirVReg,
    ) -> Result<(), BackendError> {
        let target = self.reg_of(dest);
        let lhs = self.reg_of(left);
        let rhs = self.reg_of(right);
        let _ = writeln!(self.out, "    mul.hi.u64 {target}, {lhs}, {rhs};");
        Ok(())
    }

    fn emit_compare(
        &mut self,
        dest_ty: &Ty,
        left_ty: &Ty,
        target: &str,
        lhs: &str,
        rhs: &str,
        op: BinaryOp,
    ) -> Result<(), BackendError> {
        let float = matches!(left_ty, Ty::F32 | Ty::F64);
        let suffix = if matches!(left_ty, Ty::F32) {
            "f32"
        } else if matches!(left_ty, Ty::F64) {
            "f64"
        } else if matches!(left_ty, Ty::Bool) {
            "u32"
        } else {
            int_suffix(left_ty)
        };
        let cmp = match op {
            BinaryOp::Equal => "eq",
            BinaryOp::NotEqual if float => "neu",
            BinaryOp::NotEqual => "ne",
            BinaryOp::Less => "lt",
            BinaryOp::LessEqual => "le",
            BinaryOp::Greater => "gt",
            BinaryOp::GreaterEqual => "ge",
            _ => return Err(BackendError::new("invalid PTX comparison operator")),
        };
        let pred = self.new_p();
        let _ = writeln!(self.out, "    setp.{cmp}.{suffix} {pred}, {lhs}, {rhs};");
        let mov = if is_64(dest_ty) { "b64" } else { "b32" };
        let _ = writeln!(self.out, "    selp.{mov} {target}, 1, 0, {pred};");
        Ok(())
    }

    pub fn emit_unary(&mut self, dest: MirVReg, op: UnaryOp, operand: MirVReg) {
        let ty = self.vty(dest);
        let src_ty = self.vty(operand);
        let target = self.reg_of(dest);
        let src = self.reg_of(operand);
        match op {
            UnaryOp::Negate => {
                let suffix = if matches!(ty, Ty::F32) {
                    "f32"
                } else if matches!(ty, Ty::F64) {
                    "f64"
                } else if is_64(&ty) {
                    if is_signed_ty(&ty) { "s64" } else { "u64" }
                } else if is_signed_ty(&ty) {
                    "s32"
                } else {
                    "u32"
                };
                let _ = writeln!(self.out, "    neg.{suffix} {target}, {src};");
                if !matches!(ty, Ty::F32 | Ty::F64) {
                    emit_narrow_normalize(&mut self.out, &ty, &target);
                }
            }
            UnaryOp::Not => {
                let pred = self.new_p();
                let _ = writeln!(self.out, "    setp.eq.u32 {pred}, {src}, 0;");
                let mov = if is_64(&ty) { "b64" } else { "b32" };
                let _ = writeln!(self.out, "    selp.{mov} {target}, 1, 0, {pred};");
            }
            UnaryOp::BitNot => {
                let op = if is_64(&ty) { "not.b64" } else { "not.b32" };
                let _ = writeln!(self.out, "    {op} {target}, {src};");
                emit_narrow_normalize(&mut self.out, &ty, &target);
            }
            UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => {
                let _ = src_ty;
                if dst_ne_src(&target, &src) {
                    let _ = writeln!(self.out, "    mov.{} {target}, {src};", mov_suffix(&ty));
                }
            }
        }
    }

    pub fn emit_select(
        &mut self,
        dest: MirVReg,
        condition: MirVReg,
        then_value: MirVReg,
        else_value: MirVReg,
    ) {
        let ty = self.vty(dest);
        let cond_ty = self.vty(condition);
        let cond = self.reg_of(condition);
        let then_reg = self.reg_of(then_value);
        let else_reg = self.reg_of(else_value);
        let target = self.reg_of(dest);
        let pred = self.new_p();
        if is_64(&cond_ty) {
            let _ = writeln!(self.out, "    setp.ne.b64 {pred}, {cond}, 0;");
        } else {
            let _ = writeln!(self.out, "    setp.ne.b32 {pred}, {cond}, 0;");
        }
        let op = mov_suffix(&ty);
        let _ = writeln!(
            self.out,
            "    selp.{op} {target}, {then_reg}, {else_reg}, {pred};"
        );
    }

    pub fn emit_cast(
        &mut self,
        dest: MirVReg,
        operand: MirVReg,
        target_ty: &Ty,
    ) -> Result<(), BackendError> {
        let dst_ty = self.vty(dest);
        let src_ty = self.vty(operand);
        let dst_reg = self.reg_of(dest);
        let src_reg = self.reg_of(operand);
        let dst_ty = if matches!(dst_ty, Ty::Void) {
            target_ty.clone()
        } else {
            dst_ty
        };
        convert_value(&mut self.out, &dst_ty, &dst_reg, &src_ty, &src_reg)
    }
}

fn dst_ne_src(target: &str, src: &str) -> bool {
    target != src
}

pub fn is_compare(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
    )
}
