use crate::error::BackendError;
use crate::spirv::ctx::FuncCtx;
use crate::spirv::opcodes::{
    OP_F_ORD_EQUAL, OP_F_ORD_GREATER_THAN, OP_F_ORD_GREATER_THAN_EQUAL, OP_F_ORD_LESS_THAN,
    OP_F_ORD_LESS_THAN_EQUAL, OP_F_UNORD_NOT_EQUAL, OP_I_EQUAL, OP_I_NOT_EQUAL, OP_LOGICAL_AND,
    OP_S_GREATER_THAN, OP_S_GREATER_THAN_EQUAL, OP_S_LESS_THAN, OP_S_LESS_THAN_EQUAL,
    OP_U_GREATER_THAN, OP_U_GREATER_THAN_EQUAL, OP_U_LESS_THAN, OP_U_LESS_THAN_EQUAL,
};
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{Ty, VectorElement};

impl FuncCtx<'_> {
    pub fn emit_vector_compare(
        &mut self,
        dest: u32,
        op: BinaryOp,
        left: u32,
        right: u32,
        ty: &Ty,
    ) -> Result<(), BackendError> {
        let Ty::Vector { element, lanes } = ty else {
            return Err(BackendError::new("VectorCompare requires a vector type"));
        };
        let count = u32::from(*lanes);
        let mut all: Option<u32> = None;
        for lane in 0..count {
            let lhs = self.load_lane_from_addr(left, *element, lane)?;
            let rhs = self.load_lane_from_addr(right, *element, lane)?;
            let opcode = compare_opcode(*element, op)?;
            let lane_bool = self.result_op(opcode, self.bool_ty, &[lhs, rhs]);
            all = Some(match all {
                Some(previous) => {
                    self.result_op(OP_LOGICAL_AND, self.bool_ty, &[previous, lane_bool])
                }
                None => lane_bool,
            });
        }
        let combined = all.ok_or_else(|| BackendError::new("empty vector compare"))?;
        self.store_var(dest, combined)
    }
}

fn compare_opcode(element: VectorElement, op: BinaryOp) -> Result<u32, BackendError> {
    if element.is_float() {
        return match op {
            BinaryOp::Equal => Ok(OP_F_ORD_EQUAL),
            BinaryOp::NotEqual => Ok(OP_F_UNORD_NOT_EQUAL),
            BinaryOp::Less => Ok(OP_F_ORD_LESS_THAN),
            BinaryOp::LessEqual => Ok(OP_F_ORD_LESS_THAN_EQUAL),
            BinaryOp::Greater => Ok(OP_F_ORD_GREATER_THAN),
            BinaryOp::GreaterEqual => Ok(OP_F_ORD_GREATER_THAN_EQUAL),
            _ => Err(BackendError::new("unsupported SPIR-V vector comparison")),
        };
    }
    if matches!(op, BinaryOp::Equal) {
        return Ok(OP_I_EQUAL);
    }
    if matches!(op, BinaryOp::NotEqual) {
        return Ok(OP_I_NOT_EQUAL);
    }
    let signed = element.int_kind().is_some_and(|kind| kind.is_signed());
    match (signed, op) {
        (true, BinaryOp::Less) => Ok(OP_S_LESS_THAN),
        (true, BinaryOp::LessEqual) => Ok(OP_S_LESS_THAN_EQUAL),
        (true, BinaryOp::Greater) => Ok(OP_S_GREATER_THAN),
        (true, BinaryOp::GreaterEqual) => Ok(OP_S_GREATER_THAN_EQUAL),
        (false, BinaryOp::Less) => Ok(OP_U_LESS_THAN),
        (false, BinaryOp::LessEqual) => Ok(OP_U_LESS_THAN_EQUAL),
        (false, BinaryOp::Greater) => Ok(OP_U_GREATER_THAN),
        (false, BinaryOp::GreaterEqual) => Ok(OP_U_GREATER_THAN_EQUAL),
        _ => Err(BackendError::new("unsupported SPIR-V vector comparison")),
    }
}
