use crate::error::BackendError;
use crate::spirv::ctx::{BuiltinUsage, FuncCtx};
use crate::spirv::opcodes::{
    BUILT_IN_LOCAL_INVOCATION_ID, BUILT_IN_NUM_WORKGROUPS, BUILT_IN_SUBGROUP_LOCAL_INVOCATION_ID,
    BUILT_IN_WORKGROUP_ID, DECORATION_BUILT_IN, OP_VARIABLE, STORAGE_INPUT, STORAGE_WORKGROUP,
};

fn input_vec3(ctx: &mut FuncCtx<'_>, builtin: u32) -> u32 {
    let vec3 = ctx.tt.vector(ctx.em, ctx.u32_ty, 3);
    let ptr_ty = ctx.tt.pointer(ctx.em, STORAGE_INPUT, vec3);
    let var = ctx.em.id();
    ctx.em
        .global_inst(OP_VARIABLE, &[ptr_ty, var, STORAGE_INPUT]);
    ctx.em.decorate(var, DECORATION_BUILT_IN, &[builtin]);
    ctx.interface.push(var);
    var
}

fn input_scalar(ctx: &mut FuncCtx<'_>, builtin: u32, ty: u32) -> u32 {
    let ptr_ty = ctx.tt.pointer(ctx.em, STORAGE_INPUT, ty);
    let var = ctx.em.id();
    ctx.em
        .global_inst(OP_VARIABLE, &[ptr_ty, var, STORAGE_INPUT]);
    ctx.em.decorate(var, DECORATION_BUILT_IN, &[builtin]);
    ctx.interface.push(var);
    var
}

pub fn setup_builtin_vars(ctx: &mut FuncCtx<'_>, usage: &BuiltinUsage) -> Result<(), BackendError> {
    if usage.has(BuiltinUsage::LOCAL_ID) {
        ctx.local_id_var = Some(input_vec3(ctx, BUILT_IN_LOCAL_INVOCATION_ID));
    }
    if usage.has(BuiltinUsage::SUBGROUP_LOCAL_ID) {
        let ty = ctx.u32_ty;
        ctx.subgroup_local_id_var =
            Some(input_scalar(ctx, BUILT_IN_SUBGROUP_LOCAL_INVOCATION_ID, ty));
    }
    if usage.has(BuiltinUsage::WORKGROUP_ID) {
        ctx.workgroup_id_var = Some(input_vec3(ctx, BUILT_IN_WORKGROUP_ID));
    }
    if usage.has(BuiltinUsage::NUM_WORKGROUPS) {
        ctx.num_workgroups_var = Some(input_vec3(ctx, BUILT_IN_NUM_WORKGROUPS));
    }
    if usage.has(BuiltinUsage::SHARED) {
        let words = ctx.const_u32(16384 / 4);
        let array_ty = ctx.tt.fixed_array(ctx.em, ctx.u32_ty, words);
        let block_ptr = ctx.tt.pointer(ctx.em, STORAGE_WORKGROUP, array_ty);
        let var = ctx.em.id();
        ctx.em
            .global_inst(OP_VARIABLE, &[block_ptr, var, STORAGE_WORKGROUP]);
        ctx.interface.push(var);
        ctx.shared_var = Some(var);
    }
    Ok(())
}
