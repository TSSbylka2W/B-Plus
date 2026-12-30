use crate::error::BackendError;
use crate::spirv::ctx::{FuncCtx, spv_ty};
use crate::spirv::opcodes::{
    GLSL_FMA, OP_BITWISE_AND, OP_CONVERT_F_TO_S, OP_CONVERT_F_TO_U, OP_CONVERT_S_TO_F,
    OP_CONVERT_U_TO_F, OP_F_CONVERT, OP_F_NEGATE, OP_I_ADD, OP_I_MUL, OP_I_NOT_EQUAL,
    OP_LOGICAL_NOT, OP_NOT, OP_S_CONVERT, OP_S_NEGATE, OP_SELECT, OP_SHIFT_RIGHT_LOGICAL,
    OP_U_CONVERT,
};
use crate::spirv::ops_table::{binary_opcode, int_width, is_float_ty, mask, vector_opcode};
use bpc_mir::MirConst;
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::Ty;
mod ops_ext1;
