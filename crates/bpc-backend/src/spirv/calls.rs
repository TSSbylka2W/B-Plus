use crate::error::BackendError;
use crate::spirv::ctx::{FuncCtx, vreg_id};
use crate::spirv::opcodes::{
    CAP_SHADER_CLOCK_KHR, MEMORY_ACQUIRE_RELEASE, MEMORY_CROSS_WORKGROUP, MEMORY_WORKGROUP,
    OP_COMPOSITE_EXTRACT, OP_CONTROL_BARRIER, OP_I_ADD, OP_I_MUL, OP_LOAD, OP_MEMORY_BARRIER,
    OP_READ_CLOCK_KHR, OP_U_CONVERT, SCOPE_DEVICE, SCOPE_WORKGROUP,
};
use bpc_hir::BuiltinFunction;
use bpc_mir::MirVReg;

impl FuncCtx<'_> {
    pub fn emit_call(
        &mut self,
        dest: Option<MirVReg>,
        callee: MirVReg,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        let callee_id = vreg_id(callee)?;
        let target = self
            .targets
            .get(callee_id as usize)
            .copied()
            .flatten()
            .ok_or_else(|| BackendError::new("SPIR-V call target is not a known function"))?;
        let Some(kind) = self.builtins.get(&target).copied() else {
            return Err(BackendError::new(
                "user calls must be inlined before SPIR-V emission",
            ));
        };
        self.emit_builtin(kind, dest, args)
    }

    fn emit_builtin(
        &mut self,
        kind: BuiltinFunction,
        dest: Option<MirVReg>,
        args: &[MirVReg],
    ) -> Result<(), BackendError> {
        match kind {
            BuiltinFunction::GpuThreadX => self.builtin_axis(dest, self.local_id_var, 0),
            BuiltinFunction::GpuThreadY => self.builtin_axis(dest, self.local_id_var, 1),
            BuiltinFunction::GpuThreadZ => self.builtin_axis(dest, self.local_id_var, 2),
            BuiltinFunction::GpuBlockX => self.builtin_axis(dest, self.workgroup_id_var, 0),
            BuiltinFunction::GpuBlockY => self.builtin_axis(dest, self.workgroup_id_var, 1),
            BuiltinFunction::GpuBlockZ => self.builtin_axis(dest, self.workgroup_id_var, 2),
            BuiltinFunction::GpuGridDimX => self.builtin_axis(dest, self.num_workgroups_var, 0),
            BuiltinFunction::GpuGridDimY => self.builtin_axis(dest, self.num_workgroups_var, 1),
            BuiltinFunction::GpuGridDimZ => self.builtin_axis(dest, self.num_workgroups_var, 2),
            BuiltinFunction::GpuGlobalId => self.emit_global_id(dest),
            BuiltinFunction::GpuBlockDimX => self.emit_block_dim(dest, 0),
            BuiltinFunction::GpuBlockDimY => self.emit_block_dim(dest, 1),
            BuiltinFunction::GpuBlockDimZ => self.emit_block_dim(dest, 2),
            BuiltinFunction::GpuBarrier => {
                self.emit_barrier();
                Ok(())
            }
            BuiltinFunction::GpuSharedBase => self.emit_shared_base(dest),
            BuiltinFunction::GpuClock => self.emit_clock(dest),
            BuiltinFunction::ParallelBatch => self.emit_parallel_batch(dest, args),
            other => self.emit_math_builtin(other, dest, args),
        }
    }

    fn builtin_result(dest: Option<MirVReg>) -> Result<u32, BackendError> {
        dest.map(vreg_id)
            .transpose()?
            .ok_or_else(|| BackendError::new("GPU builtin result expected"))
    }

    fn load_component(&mut self, var: u32, axis: u32) -> u32 {
        let vec3 = self.tt.vector(self.em, self.u32_ty, 3);
        let vector = self.result_op(OP_LOAD, vec3, &[var]);
        let lane = self.const_u32(axis);
        let u32_ty = self.u32_ty;
        self.result_op(OP_COMPOSITE_EXTRACT, u32_ty, &[vector, lane])
    }

    fn builtin_axis(
        &mut self,
        dest: Option<MirVReg>,
        var: Option<u32>,
        axis: u32,
    ) -> Result<(), BackendError> {
        let result = Self::builtin_result(dest)?;
        let var = var.ok_or_else(|| BackendError::new("GPU builtin input variable is missing"))?;
        let component = self.load_component(var, axis);
        let i64_ty = self.i64_ty;
        let wide = self.result_op(OP_U_CONVERT, i64_ty, &[component]);
        self.store_var(result, wide)
    }

    fn emit_block_dim(&mut self, dest: Option<MirVReg>, axis: u32) -> Result<(), BackendError> {
        let result = Self::builtin_result(dest)?;
        let size = self.local_size.get(axis as usize).copied().unwrap_or(1);
        let value = self.const_i64(i64::from(size));
        self.store_var(result, value)
    }

    fn emit_global_id(&mut self, dest: Option<MirVReg>) -> Result<(), BackendError> {
        let result = Self::builtin_result(dest)?;
        let block_var = self
            .workgroup_id_var
            .ok_or_else(|| BackendError::new("GPU global id requires workgroup id input"))?;
        let thread_var = self
            .local_id_var
            .ok_or_else(|| BackendError::new("GPU global id requires local id input"))?;
        let block = self.load_component(block_var, 0);
        let thread = self.load_component(thread_var, 0);
        let size = self.local_size.first().copied().unwrap_or(1);
        let size_id = self.const_u32(size);
        let u32_ty = self.u32_ty;
        let base = self.result_op(OP_I_MUL, u32_ty, &[block, size_id]);
        let sum = self.result_op(OP_I_ADD, u32_ty, &[base, thread]);
        let i64_ty = self.i64_ty;
        let wide = self.result_op(OP_U_CONVERT, i64_ty, &[sum]);
        self.store_var(result, wide)
    }

    fn emit_barrier(&mut self) {
        let exec_scope = self.const_u32(SCOPE_WORKGROUP);
        let mem_scope = self.const_u32(SCOPE_WORKGROUP);
        let semantics = self.const_u32(MEMORY_ACQUIRE_RELEASE | MEMORY_WORKGROUP);
        self.em
            .fn_inst(OP_CONTROL_BARRIER, &[exec_scope, mem_scope, semantics]);
        let device_scope = self.const_u32(SCOPE_DEVICE);
        let fence = self.const_u32(MEMORY_ACQUIRE_RELEASE | MEMORY_CROSS_WORKGROUP);
        self.em.fn_inst(OP_MEMORY_BARRIER, &[device_scope, fence]);
    }

    fn emit_shared_base(&mut self, dest: Option<MirVReg>) -> Result<(), BackendError> {
        let result = Self::builtin_result(dest)?;
        self.emit_shared_addr(result)
    }

    fn emit_clock(&mut self, dest: Option<MirVReg>) -> Result<(), BackendError> {
        let result = Self::builtin_result(dest)?;
        self.em.capability(CAP_SHADER_CLOCK_KHR);
        self.em.extension("SPV_KHR_shader_clock");
        let u64_ty = self.tt.int(self.em, 64, false);
        let scope = self.const_u32(SCOPE_DEVICE);
        let raw = self.result_op(OP_READ_CLOCK_KHR, u64_ty, &[scope]);
        let i64_ty = self.i64_ty;
        let value = self.bitcast_same(raw, u64_ty, i64_ty);
        self.store_var(result, value)
    }
}
