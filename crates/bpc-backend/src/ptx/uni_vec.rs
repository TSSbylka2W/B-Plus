use crate::error::BackendError;
use crate::ptx::emit_arith::{arithmetic_line, int_suffix};
use crate::ptx::types::is_64;
use crate::ptx::uni::Uni;
use crate::ptx::uni_mem::{scalar_load_op, scalar_store_op};
use crate::ptx::uni_prep::{Space, emit_narrow_normalize};
use bpc_mir::MirVReg;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{Ty, VectorElement};
use std::fmt::Write;

fn element_ty(element: VectorElement) -> Ty {
    match element {
        VectorElement::F32 => Ty::F32,
        VectorElement::F64 => Ty::F64,
        VectorElement::Int(kind) => Ty::Int(kind),
    }
}

fn scratch(uni: &mut Uni<'_>, ty: &Ty) -> String {
    match ty {
        Ty::F32 => uni.new_f(),
        Ty::F64 => uni.new_fd(),
        _ if is_64(ty) => uni.new_rd(),
        _ => uni.new_r(),
    }
}

impl Uni<'_> {
    pub fn emit_vector_binary(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(BackendError::new("vector binary on non-vector type"));
        };
        let elem_ty = element_ty(element);
        let elem_bytes = element.size();
        let dest_reg = self.reg_of(dest);
        let left_reg = self.reg_of(left);
        let right_reg = self.reg_of(right);
        let dest_space = self.space_of(dest);
        let left_space = self.space_of(left);
        let right_space = self.space_of(right);
        let load_op = scalar_load_op(&elem_ty)?;
        let store_op = scalar_store_op(&elem_ty)?;
        for lane in 0..u64::from(lanes) {
            let offset = lane * elem_bytes;
            let lhs = scratch(self, &elem_ty);
            let rhs = scratch(self, &elem_ty);
            let result = scratch(self, &elem_ty);
            let _ = writeln!(
                self.out,
                "    ld.{}.{load_op} {lhs}, {};",
                left_space.name(),
                offset_at(&left_reg, offset)
            );
            let _ = writeln!(
                self.out,
                "    ld.{}.{load_op} {rhs}, {};",
                right_space.name(),
                offset_at(&right_reg, offset)
            );
            let line = arithmetic_line(op, &elem_ty, &result, &lhs, &rhs, &self.function.name)?;
            let _ = writeln!(self.out, "    {line}");
            if !matches!(elem_ty, Ty::F32 | Ty::F64) {
                emit_narrow_normalize(&mut self.out, &elem_ty, &result);
            }
            let _ = writeln!(
                self.out,
                "    st.{}.{store_op} {}, {result};",
                dest_space.name(),
                offset_at(&dest_reg, offset)
            );
        }
        Ok(())
    }

    pub fn emit_vector_unary(
        &mut self,
        dest: MirVReg,
        op: UnaryOp,
        operand: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(BackendError::new("vector unary on non-vector type"));
        };
        let elem_ty = element_ty(element);
        let elem_bytes = element.size();
        let dest_reg = self.reg_of(dest);
        let src_reg = self.reg_of(operand);
        let dest_space = self.space_of(dest);
        let src_space = self.space_of(operand);
        let load_op = scalar_load_op(&elem_ty)?;
        let store_op = scalar_store_op(&elem_ty)?;
        for lane in 0..u64::from(lanes) {
            let offset = lane * elem_bytes;
            let value = scratch(self, &elem_ty);
            let result = scratch(self, &elem_ty);
            let _ = writeln!(
                self.out,
                "    ld.{}.{load_op} {value}, {};",
                src_space.name(),
                offset_at(&src_reg, offset)
            );
            let mode = match &elem_ty {
                Ty::F32 => "f32",
                Ty::F64 => "f64",
                _ if is_64(&elem_ty) => "b64",
                _ => "b32",
            };
            if op == UnaryOp::Negate {
                let suffix = if matches!(elem_ty, Ty::F32 | Ty::F64) {
                    mode
                } else if int_suffix(&elem_ty).starts_with('s') {
                    if is_64(&elem_ty) { "s64" } else { "s32" }
                } else if is_64(&elem_ty) {
                    "u64"
                } else {
                    "u32"
                };
                let _ = writeln!(self.out, "    neg.{suffix} {result}, {value};");
                if !matches!(elem_ty, Ty::F32 | Ty::F64) {
                    emit_narrow_normalize(&mut self.out, &elem_ty, &result);
                }
            } else {
                let _ = writeln!(self.out, "    not.{mode} {result}, {value};");
            }
            let _ = writeln!(
                self.out,
                "    st.{}.{store_op} {}, {result};",
                dest_space.name(),
                offset_at(&dest_reg, offset)
            );
        }
        Ok(())
    }

    pub fn emit_vector_compare(
        &mut self,
        dest: MirVReg,
        op: BinaryOp,
        left: MirVReg,
        right: MirVReg,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Some((element, lanes)) = ty.vector_parts() else {
            return Err(BackendError::new("vector compare on non-vector type"));
        };
        let elem_ty = element_ty(element);
        let elem_bytes = element.size();
        let left_reg = self.reg_of(left);
        let right_reg = self.reg_of(right);
        let left_space: Space = self.space_of(left);
        let right_space = self.space_of(right);
        let load_op = scalar_load_op(&elem_ty)?;
        let target = self.reg_of(dest);
        let is_float = matches!(elem_ty, Ty::F32 | Ty::F64);
        let cmp = match op {
            BinaryOp::Equal => "eq",
            BinaryOp::NotEqual => {
                if is_float {
                    "neu"
                } else {
                    "ne"
                }
            }
            BinaryOp::Less => "lt",
            BinaryOp::LessEqual => "le",
            BinaryOp::Greater => "gt",
            BinaryOp::GreaterEqual => "ge",
            _ => return Err(BackendError::new("unsupported vector comparison")),
        };
        let _ = writeln!(self.out, "    mov.u32 {target}, 1;");
        let suffix = match &elem_ty {
            Ty::F32 => "f32",
            Ty::F64 => "f64",
            other => int_suffix(other),
        };
        for lane in 0..u64::from(lanes) {
            let offset = lane * elem_bytes;
            let lhs = scratch(self, &elem_ty);
            let rhs = scratch(self, &elem_ty);
            let pred = self.new_p();
            let lane_value = self.new_r();
            let _ = writeln!(
                self.out,
                "    ld.{}.{load_op} {lhs}, {};",
                left_space.name(),
                offset_at(&left_reg, offset)
            );
            let _ = writeln!(
                self.out,
                "    ld.{}.{load_op} {rhs}, {};",
                right_space.name(),
                offset_at(&right_reg, offset)
            );
            let _ = writeln!(self.out, "    setp.{cmp}.{suffix} {pred}, {lhs}, {rhs};");
            let _ = writeln!(self.out, "    selp.b32 {lane_value}, 1, 0, {pred};");
            let _ = writeln!(self.out, "    and.b32 {target}, {target}, {lane_value};");
        }
        Ok(())
    }
}

fn offset_at(reg: &str, offset: u64) -> String {
    if offset == 0 {
        format!("[{reg}]")
    } else {
        format!("[{reg}+{offset}]")
    }
}
