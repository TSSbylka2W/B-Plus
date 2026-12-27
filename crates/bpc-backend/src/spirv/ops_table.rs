use crate::error::BackendError;
use crate::spirv::ctx::{FuncCtx, spv_ty};
use crate::spirv::opcodes::{
    OP_BITWISE_AND, OP_BITWISE_OR, OP_BITWISE_XOR, OP_F_ADD, OP_F_DIV, OP_F_MUL, OP_F_ORD_EQUAL,
    OP_F_ORD_GREATER_THAN, OP_F_ORD_GREATER_THAN_EQUAL, OP_F_ORD_LESS_THAN,
    OP_F_ORD_LESS_THAN_EQUAL, OP_F_ORD_NOT_EQUAL, OP_F_REM, OP_F_SUB, OP_I_ADD, OP_I_EQUAL,
    OP_I_MUL, OP_I_NOT_EQUAL, OP_I_SUB, OP_LOGICAL_AND, OP_LOGICAL_EQUAL, OP_LOGICAL_NOT_EQUAL,
    OP_LOGICAL_OR, OP_S_DIV, OP_S_GREATER_THAN, OP_S_GREATER_THAN_EQUAL, OP_S_LESS_THAN,
    OP_S_LESS_THAN_EQUAL, OP_S_REM, OP_SHIFT_LEFT_LOGICAL, OP_SHIFT_RIGHT_ARITHMETIC,
    OP_SHIFT_RIGHT_LOGICAL, OP_U_DIV, OP_U_GREATER_THAN, OP_U_GREATER_THAN_EQUAL, OP_U_LESS_THAN,
    OP_U_LESS_THAN_EQUAL, OP_U_MOD,
};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{Ty, VectorElement};
pub fn mask(bits: u64, width: u32) -> u64 {
    if width >= 64 {
        bits
    } else {
        bits & ((1_u64 << width) - 1)
    }
}

pub fn int_width(ty: &Ty) -> Result<u32, BackendError> {
    match ty {
        Ty::Int(kind) => Ok(kind.bits()),
        _ => Err(BackendError::new("expected integer type")),
    }
}

pub fn is_float_ty(ty: &Ty) -> bool {
    match ty {
        Ty::F32 | Ty::F64 => true,
        Ty::Vector { element, .. } => element.is_float(),
        _ => false,
    }
}

pub fn binary_opcode(
    ty: &Ty,
    op: BinaryOp,
    ctx: &mut FuncCtx<'_>,
) -> Result<(u32, u32), BackendError> {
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
        return Err(BackendError::new(format!(
            "unsupported SPIR-V binary operand `{ty:?}`"
        )));
    };
    let signed = kind.is_signed();
    let opcode = match op {
        BinaryOp::Add => OP_I_ADD,
        BinaryOp::Subtract => OP_I_SUB,
        BinaryOp::Multiply => OP_I_MUL,
        BinaryOp::Divide => {
            if signed {
                OP_S_DIV
            } else {
                OP_U_DIV
            }
        }
        BinaryOp::Remainder => {
            if signed {
                OP_S_REM
            } else {
                OP_U_MOD
            }
        }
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
        BinaryOp::Less => {
            if signed {
                OP_S_LESS_THAN
            } else {
                OP_U_LESS_THAN
            }
        }
        BinaryOp::LessEqual => {
            if signed {
                OP_S_LESS_THAN_EQUAL
            } else {
                OP_U_LESS_THAN_EQUAL
            }
        }
        BinaryOp::Greater => {
            if signed {
                OP_S_GREATER_THAN
            } else {
                OP_U_GREATER_THAN
            }
        }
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

pub fn is_comparison(op: BinaryOp) -> bool {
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

pub fn float_opcode(op: BinaryOp) -> Result<u32, BackendError> {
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

pub fn vector_opcode(element: VectorElement, op: BinaryOp) -> Result<u32, BackendError> {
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
        BinaryOp::ShiftRight => Ok(if signed {
            OP_SHIFT_RIGHT_ARITHMETIC
        } else {
            OP_SHIFT_RIGHT_LOGICAL
        }),
        _ => Err(BackendError::new("unsupported integer vector operator")),
    }
}
