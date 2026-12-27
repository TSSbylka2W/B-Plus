use crate::error::BackendError;
use crate::ptx::emit::FnEmit;
use crate::ptx::emit_arith::{
    arithmetic_line, compare_op, emit_float_const, emit_int_const, emit_scale, float_suffix,
    int_suffix, is_signed_ty,
};
use crate::ptx::types::{is_64, reg, vreg_ty};
use bpc_mir::{MirConst, MirVReg};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
use std::fmt::Write;

impl FnEmit<'_> {
    pub(crate) fn emit_const(
        &mut self,
        dest: MirVReg,
        value: &MirConst,
    ) -> Result<(), BackendError> {
        let ty = vreg_ty(self.function, dest);
        let target = reg(&ty, dest.index());
        match value {
            MirConst::Int(bits) => emit_int_const(&mut self.out, &ty, &target, *bits),
            MirConst::Float(text) => {
                emit_float_const(&mut self.out, &self.function.name, &ty, &target, text)
            }
            MirConst::Null => {
                let _ = writeln!(self.out, "    mov.b64 {target}, 0;");
                Ok(())
            }
            other => Err(BackendError::new(format!(
                "kernel `{}`: constant kind {other:?} is not supported by PTX",
                self.function.name
            ))),
        }
    }

    pub(crate) fn emit_binary(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
    ) -> Result<(), BackendError> {
        let ty = vreg_ty(self.function, dest);
        let left_ty = vreg_ty(self.function, left);
        let right_ty = vreg_ty(self.function, right);
        let target = reg(&ty, dest.index());
        let lhs = reg(&left_ty, left.index());
        let rhs = reg(&right_ty, right.index());
        if op == BinaryOp::Add
            && matches!(ty, Ty::F32 | Ty::F64)
            && let Some(&(a, b, addend)) = self.mul_map.get(&dest)
        {
            let ra = reg(&vreg_ty(self.function, a), a.index());
            let rb = reg(&vreg_ty(self.function, b), b.index());
            let rc = reg(&vreg_ty(self.function, addend), addend.index());
            let suffix = float_suffix(&ty);
            let _ = writeln!(self.out, "    fma.rn.{suffix} {target}, {ra}, {rb}, {rc};");
            return Ok(());
        }
        if let Some(cmp) = compare_op(op) {
            let suffix = if matches!(left_ty, Ty::F32 | Ty::F64) {
                float_suffix(&left_ty)
            } else {
                int_suffix(&left_ty)
            };
            let _ = writeln!(self.out, "    setp.{cmp}.{suffix} %p1, {lhs}, {rhs};");
            let _ = writeln!(self.out, "    selp.u32 {target}, 1, 0, %p1;");
            return Ok(());
        }
        let kernel = self.function.name.as_str();
        let line = arithmetic_line(op, &ty, &target, &lhs, &rhs, kernel)?;
        let _ = writeln!(self.out, "    {line}");
        Ok(())
    }

    pub(crate) fn emit_unary(
        &mut self,
        dest: MirVReg,
        op: UnaryOp,
        operand: MirVReg,
    ) -> Result<(), BackendError> {
        let ty = vreg_ty(self.function, dest);
        let src_ty = vreg_ty(self.function, operand);
        let target = reg(&ty, dest.index());
        let src = reg(&src_ty, operand.index());
        match op {
            UnaryOp::Negate => {
                let suffix = if matches!(ty, Ty::F32 | Ty::F64) {
                    float_suffix(&ty)
                } else {
                    int_suffix(&ty)
                };
                let _ = writeln!(self.out, "    neg.{suffix} {target}, {src};");
                Ok(())
            }
            UnaryOp::Not => {
                let src_tok = if matches!(src_ty, Ty::F32 | Ty::F64) {
                    float_suffix(&src_ty)
                } else {
                    int_suffix(&src_ty)
                };
                let _ = writeln!(self.out, "    setp.eq.{src_tok} %p1, {src}, 0;");
                let _ = writeln!(self.out, "    selp.u32 {target}, 1, 0, %p1;");
                Ok(())
            }
            UnaryOp::BitNot => {
                let bits = if is_64(&ty) { "b64" } else { "b32" };
                let _ = writeln!(self.out, "    not.{bits} {target}, {src};");
                Ok(())
            }
            UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => {
                Err(BackendError::new(format!(
                    "kernel `{}`: unary operator {op:?} is not supported by PTX",
                    self.function.name
                )))
            }
        }
    }

    pub(crate) fn emit_select(
        &mut self,
        dest: MirVReg,
        condition: MirVReg,
        then_value: MirVReg,
        else_value: MirVReg,
    ) -> Result<(), BackendError> {
        let ty = vreg_ty(self.function, dest);
        let cond = reg(&vreg_ty(self.function, condition), condition.index());
        let then_reg = reg(&vreg_ty(self.function, then_value), then_value.index());
        let else_reg = reg(&vreg_ty(self.function, else_value), else_value.index());
        let target = reg(&ty, dest.index());
        let op = match ty {
            Ty::F32 => "f32",
            Ty::F64 => "f64",
            _ if is_64(&ty) => "b64",
            _ => "b32",
        };
        let _ = writeln!(self.out, "    setp.ne.b32 %p1, {cond}, 0;");
        let _ = writeln!(
            self.out,
            "    selp.{op} {target}, {then_reg}, {else_reg}, %p1;"
        );
        Ok(())
    }

    pub(crate) fn emit_index(
        &mut self,
        dest: MirVReg,
        base: MirVReg,
        index: MirVReg,
        scale: u32,
    ) -> Result<(), BackendError> {
        let base_ty = vreg_ty(self.function, base);
        let index_ty = vreg_ty(self.function, index);
        let target = reg(&vreg_ty(self.function, dest), dest.index());
        let base_reg = reg(&base_ty, base.index());
        let index_reg = reg(&index_ty, index.index());
        let wide = self.tmp_rd(0);
        let scaled = self.tmp_rd(1);
        if is_64(&index_ty) {
            let _ = writeln!(self.out, "    mov.b64 {wide}, {index_reg};");
        } else if is_signed_ty(&index_ty) {
            let _ = writeln!(self.out, "    cvt.s64.s32 {wide}, {index_reg};");
        } else {
            let _ = writeln!(self.out, "    cvt.u64.u32 {wide}, {index_reg};");
        }
        emit_scale(&mut self.out, &wide, &scaled, scale);
        let _ = writeln!(self.out, "    add.u64 {target}, {base_reg}, {scaled};");
        Ok(())
    }

    pub(crate) fn emit_vector_binary(
        &mut self,
        _dest: MirVReg,
        _op: BinaryOp,
        _left: MirVReg,
        _right: MirVReg,
        _ty: &Ty,
    ) -> Result<(), BackendError> {
        Err(BackendError::new(format!(
            "kernel `{}`: vector operations are only supported in bitplane kernels",
            self.function.name
        )))
    }

    pub(crate) fn emit_vector_unary(
        &mut self,
        _dest: MirVReg,
        _op: UnaryOp,
        _operand: MirVReg,
        _ty: &Ty,
    ) -> Result<(), BackendError> {
        Err(BackendError::new(format!(
            "kernel `{}`: vector operations are only supported in bitplane kernels",
            self.function.name
        )))
    }
}
