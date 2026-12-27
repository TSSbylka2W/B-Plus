use crate::error::BackendError;
use crate::spirv::ctx::{FuncCtx, spv_ty};
use crate::spirv::opcodes::*;
use bpc_mir::MirConst;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{Ty, VectorElement};

impl<'a> FuncCtx<'a> {
    pub(crate) fn emit_const(&mut self, dest: u32, value: &MirConst) -> Result<(), BackendError> {
        let ty = self.vreg_ty(dest)?;
        if matches!(ty, Ty::Void) {
            return Ok(());
        }
        let id = match value {
            MirConst::Int(bits) => {
                let Ty::Int(kind) = ty else {
                    return Err(BackendError::new("integer constant for non-integer MIR vreg"));
                };
                let ty_id = self.tt.int(self.em, kind.bits(), kind.is_signed());
                let masked = mask(*bits, kind.bits());
                self.tt.const_int(self.em, ty_id, kind.bits(), masked)
            }
            MirConst::Float(text) => self.float_const(&ty, text)?,
            MirConst::Null => {
                let ty_id = spv_ty(self.tt, self.em, &ty)?;
                self.tt.const_null(self.em, ty_id)
            }
            _ => {
                return Err(BackendError::new(format!(
                    "unsupported MIR constant `{value:?}` in SPIR-V"
                )));
            }
        };
        self.store_var(dest, id)
    }

    fn float_const(&mut self, ty: &Ty, text: &str) -> Result<u32, BackendError> {
        match ty {
            Ty::F32 => {
                let value = text
                    .parse::<f32>()
                    .map_err(|_| BackendError::new(format!("invalid f32 constant `{text}`")))?;
                Ok(self.tt.const_f32(self.em, value.to_bits()))
            }
            Ty::F64 => {
                let value = text
                    .parse::<f64>()
                    .map_err(|_| BackendError::new(format!("invalid f64 constant `{text}`")))?;
                Ok(self.tt.const_f64(self.em, value.to_bits()))
            }
            _ => Err(BackendError::new("floating constant for non-float MIR vreg")),
        }
    }

    pub(crate) fn emit_binary(
        &mut self,
        dest: u32,
        op: BinaryOp,
        left: u32,
        right: u32,
    ) -> Result<(), BackendError> {
        let left_ty = self.vreg_ty(left)?;
        let left_val = self.load_var(left)?;
        let right_val = self.load_var(right)?;
        let (opcode, result_ty) = binary_opcode(&left_ty, op, self)?;
        let id = self.result_op(opcode, result_ty, &[left_val.id, right_val.id]);
        self.store_var(dest, id)
    }

    pub(crate) fn emit_unary(
        &mut self,
        dest: u32,
        op: UnaryOp,
        operand: u32,
    ) -> Result<(), BackendError> {
        let src_ty = self.vreg_ty(operand)?;
        let value = self.load_var(operand)?;
        let result_ty = spv_ty(self.tt, self.em, &src_ty)?;
        let id = match op {
            UnaryOp::Negate => {
                let opcode = if is_float_ty(&src_ty) { OP_F_NEGATE } else { OP_S_NEGATE };
                self.result_op(opcode, result_ty, &[value.id])
            }
            UnaryOp::Not => self.result_op(OP_LOGICAL_NOT, result_ty, &[value.id]),
            UnaryOp::BitNot => self.result_op(OP_NOT, result_ty, &[value.id]),
            UnaryOp::Reference | UnaryOp::MutableReference | UnaryOp::Dereference => value.id,
        };
        self.store_var(dest, id)
    }

    pub(crate) fn emit_cast(
        &mut self,
        dest: u32,
        operand: u32,
        target: &Ty,
    ) -> Result<(), BackendError> {
        let source = self.vreg_ty(operand)?;
        let value = self.load_var(operand)?;
        let target_ty = spv_ty(self.tt, self.em, target)?;
        if self.vars.get(&dest).is_none() {
            return Ok(());
        }
        let id = self.cast_value(&source, target, value.id, target_ty)?;
        self.store_var(dest, id)
    }

    fn cast_value(
        &mut self,
        source: &Ty,
        target: &Ty,
        value: u32,
        target_ty: u32,
    ) -> Result<u32, BackendError> {
        if source == target {
            return Ok(value);
        }
        let source_ty = spv_ty(self.tt, self.em, source)?;
        match (source, target) {
            (Ty::Int(src), Ty::Int(dst)) => {
                if src.bits() == dst.bits() {
                    return Ok(value);
                }
                let opcode = if src.is_signed() { OP_S_CONVERT } else { OP_U_CONVERT };
                Ok(self.result_op(opcode, target_ty, &[value]))
            }
            (Ty::F32, Ty::F64) | (Ty::F64, Ty::F32) => {
                Ok(self.result_op(OP_F_CONVERT, target_ty, &[value]))
            }
            (Ty::Int(src), Ty::F32 | Ty::F64) => {
                let opcode = if src.is_signed() { OP_CONVERT_S_TO_F } else { OP_CONVERT_U_TO_F };
                Ok(self.result_op(opcode, target_ty, &[value]))
            }
            (Ty::F32 | Ty::F64, Ty::Int(dst)) => {
                let opcode = if dst.is_signed() { OP_CONVERT_F_TO_S } else { OP_CONVERT_F_TO_U };
                Ok(self.result_op(opcode, target_ty, &[value]))
            }
            (Ty::Bool, Ty::Int(dst)) => {
                let one = self.tt.const_int(self.em, target_ty, dst.bits(), 1);
                let zero = self.tt.const_int(self.em, target_ty, dst.bits(), 0);
                Ok(self.result_op(OP_SELECT, target_ty, &[value, one, zero]))
            }
            (Ty::Int(_), Ty::Bool) => {
                let zero = self.tt.const_int(self.em, source_ty, int_width(source)?, 0);
                Ok(self.result_op(OP_I_NOT_EQUAL, target_ty, &[value, zero]))
            }
            _ => Err(BackendError::new(format!(
                "unsupported SPIR-V cast from `{source:?}` to `{target:?}`"
            ))),
        }
    }

    pub(crate) fn emit_select(
        &mut self,
        dest: u32,
        condition: u32,
        then_value: u32,
        else_value: u32,
    ) -> Result<(), BackendError> {
        let cond = self.load_var(condition)?;
        let then_val = self.load_var(then_value)?;
        let else_val = self.load_var(else_value)?;
        let ty = self.vreg_ty(then_value)?;
        let ty_id = spv_ty(self.tt, self.em, &ty)?;
        let id = self.result_op(OP_SELECT, ty_id, &[cond.id, then_val.id, else_val.id]);
        self.store_var(dest, id)
    }

    pub(crate) fn emit_vector_binary(
        &mut self,
        dest: u32,
        op: BinaryOp,
        left: u32,
        right: u32,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Ty::Vector { element, lanes } = ty else {
            return Err(BackendError::new("VectorBinary requires a vector type"));
        };
        let vec_ty = spv_ty(self.tt, self.em, ty)?;
        let comp_ty = component_ty(self, *element)?;
        let left_vec = self.load_vec_from_addr(left, vec_ty, comp_ty, u32::from(*lanes))?;
        let right_vec = self.load_vec_from_addr(right, vec_ty, comp_ty, u32::from(*lanes))?;
        let opcode = vector_opcode(*element, op)?;
        let result = self.result_op(opcode, vec_ty, &[left_vec, right_vec]);
        self.store_vec_to_addr(dest, result, comp_ty, u32::from(*lanes), vec_ty)
    }

    pub(crate) fn emit_vector_unary(
        &mut self,
        dest: u32,
        op: UnaryOp,
        operand: u32,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Ty::Vector { element, lanes } = ty else {
            return Err(BackendError::new("VectorUnary requires a vector type"));
        };
        let vec_ty = spv_ty(self.tt, self.em, ty)?;
        let comp_ty = component_ty(self, *element)?;
        let input = self.load_vec_from_addr(operand, vec_ty, comp_ty, u32::from(*lanes))?;
        let opcode = match op {
            UnaryOp::Negate => {
                if element.is_float() {
                    OP_F_NEGATE
                } else {
                    OP_S_NEGATE
                }
            }
            UnaryOp::BitNot => OP_NOT,
            UnaryOp::Not => OP_LOGICAL_NOT,
            _ => {
                return Err(BackendError::new("unsupported vector unary operator"));
            }
        };
        let result = self.result_op(opcode, vec_ty, &[input]);
        self.store_vec_to_addr(dest, result, comp_ty, u32::from(*lanes), vec_ty)
    }
}

fn mask(bits: u64, width: u32) -> u64 {
    if width >= 64 {
        bits
    } else {
        bits & ((1_u64 << width) - 1)
    }
}

fn int_width(ty: &Ty) -> Result<u32, BackendError> {
    match ty {
        Ty::Int(kind) => Ok(kind.bits()),
        _ => Err(BackendError::new("expected integer type")),
    }
}

fn is_float_ty(ty: &Ty) -> bool {
    match ty {
        Ty::F32 | Ty::F64 => true,
        Ty::Vector { element, .. } => element.is_float(),
        _ => false,
    }
}

fn binary_opcode(ty: &Ty, op: BinaryOp, ctx: &mut FuncCtx<'_>) -> Result<(u32, u32), BackendError> {
    if matches!(ty, Ty::Bool) {
        let bool_ty = ctx.bool_ty;
        let opcode = match op {
            BinaryOp::LogicalAnd => OP_LOGICAL_AND,
            BinaryOp::LogicalOr => OP_LOGICAL_OR,
            BinaryOp::Equal => OP_LOGICAL_EQUAL,
            BinaryOp::NotEqual => OP_LOGICAL_NOT_EQUAL,
            _ => return Err(BackendError::new("unsupported boolean SPIR-V operator")),
        };
        return Ok((opcode, bool_ty));
    }
    if matches!(ty, Ty::F32 | Ty::F64) {
        let opcode = float_opcode(op)?;
        let result_ty = if is_comparison(op) {
            ctx.bool_ty
        } else {
            spv_ty(ctx.tt, ctx.em, ty)?
        };
        return Ok((opcode, result_ty));
    }
    let Ty::Int(kind) = ty else {
        return Err(BackendError::new(format!("unsupported SPIR-V binary operand `{ty:?}`")));
    };
    let signed = kind.is_signed();
    let opcode = match op {
        BinaryOp::Add => OP_I_ADD,
        BinaryOp::Subtract => OP_I_SUB,
        BinaryOp::Multiply => OP_I_MUL,
        BinaryOp::Divide => if signed { OP_S_DIV } else { OP_U_DIV },
        BinaryOp::Remainder => if signed { OP_S_REM } else { OP_U_MOD },
        BinaryOp::BitAnd => OP_BITWISE_AND,
        BinaryOp::BitOr => OP_BITWISE_OR,
        BinaryOp::BitXor => OP_BITWISE_XOR,
        BinaryOp::ShiftLeft => OP_SHIFT_LEFT_LOGICAL,
        BinaryOp::ShiftRight => {
            if signed {
                OP_SHIFT_RIGHT_ARITHMETIC
            } else {
                OP_SHIFT_RIGHT_LOGICAL
            }
        }
        BinaryOp::Equal => OP_I_EQUAL,
        BinaryOp::NotEqual => OP_I_NOT_EQUAL,
        BinaryOp::Less => if signed { OP_S_LESS_THAN } else { OP_U_LESS_THAN },
        BinaryOp::LessEqual => if signed { OP_S_LESS_THAN_EQUAL } else { OP_U_LESS_THAN_EQUAL },
        BinaryOp::Greater => if signed { OP_S_GREATER_THAN } else { OP_U_GREATER_THAN },
        BinaryOp::GreaterEqual => {
            if signed {
                OP_S_GREATER_THAN_EQUAL
            } else {
                OP_U_GREATER_THAN_EQUAL
            }
        }
        BinaryOp::LogicalAnd | BinaryOp::LogicalOr => {
            return Err(BackendError::new("logical operator on integer in SPIR-V"));
        }
    };
    let result_ty = if is_comparison(op) {
        ctx.bool_ty
    } else {
        spv_ty(ctx.tt, ctx.em, ty)?
    };
    Ok((opcode, result_ty))
}

fn is_comparison(op: BinaryOp) -> bool {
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

fn float_opcode(op: BinaryOp) -> Result<u32, BackendError> {
    match op {
        BinaryOp::Add => Ok(OP_F_ADD),
        BinaryOp::Subtract => Ok(OP_F_SUB),
        BinaryOp::Multiply => Ok(OP_F_MUL),
        BinaryOp::Divide => Ok(OP_F_DIV),
        BinaryOp::Remainder => Ok(OP_F_REM),
        BinaryOp::Equal => Ok(OP_F_ORD_EQUAL),
        BinaryOp::NotEqual => Ok(OP_F_ORD_NOT_EQUAL),
        BinaryOp::Less => Ok(OP_F_ORD_LESS_THAN),
        BinaryOp::LessEqual => Ok(OP_F_ORD_LESS_THAN_EQUAL),
        BinaryOp::Greater => Ok(OP_F_ORD_GREATER_THAN),
        BinaryOp::GreaterEqual => Ok(OP_F_ORD_GREATER_THAN_EQUAL),
        _ => Err(BackendError::new("unsupported floating SPIR-V operator")),
    }
}

fn component_ty(ctx: &mut FuncCtx<'_>, element: VectorElement) -> Result<u32, BackendError> {
    match element {
        VectorElement::F32 => Ok(ctx.tt.float(ctx.em, 32)),
        VectorElement::F64 => Ok(ctx.tt.float(ctx.em, 64)),
        VectorElement::Int(kind) => Ok(ctx.tt.int(ctx.em, kind.bits(), kind.is_signed())),
    }
}

fn vector_opcode(element: VectorElement, op: BinaryOp) -> Result<u32, BackendError> {
    if element.is_float() {
        return float_opcode(op);
    }
    let signed = element.int_kind().is_some_and(|kind| kind.is_signed());
    match op {
        BinaryOp::Add => Ok(OP_I_ADD),
        BinaryOp::Subtract => Ok(OP_I_SUB),
        BinaryOp::Multiply => Ok(OP_I_MUL),
        BinaryOp::Divide => Ok(if signed { OP_S_DIV } else { OP_U_DIV }),
        BinaryOp::Remainder => Ok(if signed { OP_S_REM } else { OP_U_MOD }),
        BinaryOp::BitAnd => Ok(OP_BITWISE_AND),
        BinaryOp::BitOr => Ok(OP_BITWISE_OR),
        BinaryOp::BitXor => Ok(OP_BITWISE_XOR),
        BinaryOp::ShiftLeft => Ok(OP_SHIFT_LEFT_LOGICAL),
        BinaryOp::ShiftRight => {
            Ok(if signed { OP_SHIFT_RIGHT_ARITHMETIC } else { OP_SHIFT_RIGHT_LOGICAL })
        }
        _ => Err(BackendError::new("unsupported integer vector operator")),
    }
}
