use crate::error::BackendError;
use crate::spirv::ctx::{Addr, FuncCtx, vreg_id};
use crate::spirv::opcodes::{
    CAP_ATOMIC_FLOAT32_ADD_EXT, CAP_DOT_PACKED, CAP_DOT_PRODUCT, CAP_INT64_ATOMICS, GLSL_COS,
    GLSL_EXP2, GLSL_F_MAX, GLSL_F_MIN, GLSL_FA_ABS, GLSL_FLOOR, GLSL_FMA, GLSL_INVERSE_SQRT,
    GLSL_LOG2, GLSL_SIN, GLSL_SQRT, GLSL_TANH, MEMORY_ACQUIRE_RELEASE, MEMORY_CROSS_WORKGROUP,
    OP_ACCESS_CHAIN, OP_ATOMIC_COMPARE_EXCHANGE, OP_ATOMIC_F_ADD_EXT, OP_ATOMIC_I_ADD,
    OP_BIT_COUNT, OP_F_DIV, OP_I_ADD, OP_S_CONVERT, OP_S_DOT, OP_U_CONVERT, PACKED_VECTOR_4X8,
    SCOPE_DEVICE,
};
use bpc_hir::BuiltinFunction;
use bpc_mir::MirVReg;
use bpc_typecheck::{IntKind, Ty};

impl FuncCtx<'_> {
    pub fn emit_math_builtin(
        &mut self,
        kind: BuiltinFunction,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        match kind {
            BuiltinFunction::GpuSqrt
            | BuiltinFunction::GpuRsqrt
            | BuiltinFunction::GpuExp2
            | BuiltinFunction::GpuLog2
            | BuiltinFunction::GpuSin
            | BuiltinFunction::GpuCos
            | BuiltinFunction::GpuTanh
            | BuiltinFunction::GpuRcp
            | BuiltinFunction::GpuFloor
            | BuiltinFunction::GpuAbs => self.emit_unary_math(kind, dest, args),
            BuiltinFunction::GpuMin | BuiltinFunction::GpuMax => {
                self.emit_binary_math(kind, dest, args)
            }
            BuiltinFunction::GpuFma => self.emit_fma(dest, args),
            BuiltinFunction::GpuPopc => self.emit_popc(dest, args),
            BuiltinFunction::GpuDp4a => self.emit_dp4a(dest, args),
            BuiltinFunction::GpuAtomicAddI64
            | BuiltinFunction::GpuAtomicAddF32
            | BuiltinFunction::GpuAtomicCasI64 => self.emit_atomic(kind, dest, args),
            other => Err(BackendError::new(format!(
                "kernel `{}`: builtin {other:?} is not supported in SPIR-V",
                self.function.name
            ))),
        }
    }

    fn result_var(dest: Option<MirVReg>) -> Result<u32, BackendError> {
        dest.map(vreg_id)
            .transpose()?
            .ok_or_else(|| BackendError::new("GPU intrinsic result expected"))
    }

    fn arg_vreg(args: &[MirVReg], index: usize) -> Result<u32, BackendError> {
        args.get(index)
            .copied()
            .map(vreg_id)
            .transpose()?
            .ok_or_else(|| BackendError::new("GPU intrinsic argument missing"))
    }

    fn arg_f32(&mut self, args: &[MirVReg], index: usize) -> Result<u32, BackendError> {
        let vreg = Self::arg_vreg(args, index)?;
        let value = self.load_var(vreg)?;
        Ok(value.id)
    }

    fn glsl_unary(&mut self, instruction: u32, value: u32) -> u32 {
        let glsl = self.tt.glsl(self.em);
        let f32_ty = self.f32_ty;
        self.tt
            .ext_inst(self.em, f32_ty, glsl, instruction, &[value])
    }

    fn emit_unary_math(
        &mut self,
        kind: BuiltinFunction,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let result = Self::result_var(dest)?;
        let value = self.arg_f32(args, 0)?;
        let id = match kind {
            BuiltinFunction::GpuRcp => {
                let f32_ty = self.f32_ty;
                let one = self.const_f32(1.0);
                self.result_op(OP_F_DIV, f32_ty, &[one, value])
            }
            other => {
                let instruction = match other {
                    BuiltinFunction::GpuSqrt => GLSL_SQRT,
                    BuiltinFunction::GpuRsqrt => GLSL_INVERSE_SQRT,
                    BuiltinFunction::GpuExp2 => GLSL_EXP2,
                    BuiltinFunction::GpuLog2 => GLSL_LOG2,
                    BuiltinFunction::GpuSin => GLSL_SIN,
                    BuiltinFunction::GpuCos => GLSL_COS,
                    BuiltinFunction::GpuTanh => GLSL_TANH,
                    BuiltinFunction::GpuFloor => GLSL_FLOOR,
                    BuiltinFunction::GpuAbs => GLSL_FA_ABS,
                    _ => return Err(BackendError::new("not a unary GPU math intrinsic")),
                };
                self.glsl_unary(instruction, value)
            }
        };
        self.store_var(result, id)
    }

    fn emit_binary_math(
        &mut self,
        kind: BuiltinFunction,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let result = Self::result_var(dest)?;
        let left = self.arg_f32(args, 0)?;
        let right = self.arg_f32(args, 1)?;
        let glsl = self.tt.glsl(self.em);
        let instruction = if kind == BuiltinFunction::GpuMin {
            GLSL_F_MIN
        } else {
            GLSL_F_MAX
        };
        let f32_ty = self.f32_ty;
        let id = self
            .tt
            .ext_inst(self.em, f32_ty, glsl, instruction, &[left, right]);
        self.store_var(result, id)
    }

    fn emit_fma(&mut self, dest: Option<MirVReg>, args: &[MirVReg]) -> Result<(), BackendError> {
        let result = Self::result_var(dest)?;
        let a = self.arg_f32(args, 0)?;
        let b = self.arg_f32(args, 1)?;
        let c = self.arg_f32(args, 2)?;
        let glsl = self.tt.glsl(self.em);
        let f32_ty = self.f32_ty;
        let id = self
            .tt
            .ext_inst(self.em, f32_ty, glsl, GLSL_FMA, &[a, b, c]);
        self.store_var(result, id)
    }

    fn emit_popc(&mut self, dest: Option<MirVReg>, args: &[MirVReg]) -> Result<(), BackendError> {
        let result = Self::result_var(dest)?;
        let vreg = Self::arg_vreg(args, 0)?;
        let value = self.load_i64_value(vreg)?;
        let u64_ty = self.tt.int(self.em, 64, false);
        let i64_ty = self.i64_ty;
        let bits = self.bitcast_same(value, i64_ty, u64_ty);
        let count = self.result_op(OP_BIT_COUNT, u64_ty, &[bits]);
        let signed = self.bitcast_same(count, u64_ty, i64_ty);
        self.store_var(result, signed)
    }

    fn emit_dp4a(&mut self, dest: Option<MirVReg>, args: &[MirVReg]) -> Result<(), BackendError> {
        let result = Self::result_var(dest)?;
        self.em.capability(CAP_DOT_PACKED);
        self.em.capability(CAP_DOT_PRODUCT);
        self.em.extension("SPV_KHR_integer_dot_product");
        let a = self.load_i64_value(Self::arg_vreg(args, 0)?)?;
        let b = self.load_i64_value(Self::arg_vreg(args, 1)?)?;
        let c = self.load_i64_value(Self::arg_vreg(args, 2)?)?;
        let i32_ty = self.tt.int(self.em, 32, true);
        let i64_ty = self.i64_ty;
        let a32 = self.result_op(OP_U_CONVERT, i32_ty, &[a]);
        let b32 = self.result_op(OP_U_CONVERT, i32_ty, &[b]);
        let dot = self.result_op(OP_S_DOT, i32_ty, &[a32, b32, PACKED_VECTOR_4X8]);
        let wide = self.result_op(OP_S_CONVERT, i64_ty, &[dot]);
        let sum = self.result_op(OP_I_ADD, i64_ty, &[wide, c]);
        self.store_var(result, sum)
    }

    fn emit_atomic(
        &mut self,
        kind: BuiltinFunction,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let result = Self::result_var(dest)?;
        let address = Self::arg_vreg(args, 0)?;
        let expected = if matches!(kind, BuiltinFunction::GpuAtomicAddF32) {
            Ty::F32
        } else {
            Ty::Int(IntKind::I64)
        };
        let pointer = self.atomic_pointer(address, &expected)?;
        let scope = self.const_u32(SCOPE_DEVICE);
        let semantics = self.const_u32(MEMORY_ACQUIRE_RELEASE | MEMORY_CROSS_WORKGROUP);
        let id = match kind {
            BuiltinFunction::GpuAtomicAddI64 => {
                self.em.capability(CAP_INT64_ATOMICS);
                let value = self.load_i64_value(Self::arg_vreg(args, 1)?)?;
                self.result_op(
                    OP_ATOMIC_I_ADD,
                    self.i64_ty,
                    &[pointer, scope, semantics, value],
                )
            }
            BuiltinFunction::GpuAtomicAddF32 => {
                self.em.capability(CAP_ATOMIC_FLOAT32_ADD_EXT);
                self.em.extension("SPV_EXT_shader_atomic_float_add");
                let value = self.arg_f32(args, 1)?;
                let f32_ty = self.f32_ty;
                self.result_op(
                    OP_ATOMIC_F_ADD_EXT,
                    f32_ty,
                    &[pointer, scope, semantics, value],
                )
            }
            BuiltinFunction::GpuAtomicCasI64 => {
                self.em.capability(CAP_INT64_ATOMICS);
                let compare = self.load_i64_value(Self::arg_vreg(args, 1)?)?;
                let replacement = self.load_i64_value(Self::arg_vreg(args, 2)?)?;
                let unequal = self.const_u32(MEMORY_ACQUIRE_RELEASE | MEMORY_CROSS_WORKGROUP);
                self.result_op(
                    OP_ATOMIC_COMPARE_EXCHANGE,
                    self.i64_ty,
                    &[pointer, scope, semantics, unequal, compare, replacement],
                )
            }
            _ => return Err(BackendError::new("not a GPU atomic intrinsic")),
        };
        self.store_var(result, id)
    }

    fn atomic_pointer(&mut self, address: u32, expected: &Ty) -> Result<u32, BackendError> {
        let target = self.addr_of(address)?;
        let Addr::Global {
            var,
            elem,
            elem_ptr_ty,
            stride,
            byte_offset,
            ..
        } = target
        else {
            return Err(BackendError::new(
                "GPU atomics require a storage buffer pointer in SPIR-V",
            ));
        };
        if &elem != expected {
            return Err(BackendError::new(format!(
                "GPU atomic expects {expected:?} element but pointer targets {elem:?}"
            )));
        }
        let index = match byte_offset {
            Some(offset) => self.shift_right_bytes(offset, stride)?,
            None => self.const_i64(0),
        };
        let zero = self.const_u32(0);
        Ok(self.result_op(OP_ACCESS_CHAIN, elem_ptr_ty, &[var, zero, index]))
    }
}
