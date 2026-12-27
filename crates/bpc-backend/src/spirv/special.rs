use crate::error::BackendError;
use crate::spirv::ctx::{pointee, vreg_id};
use crate::spirv::emitter::Emitter;
use crate::spirv::opcodes::*;
use crate::spirv::types::TypeTable;
use bpc_mir::MirFunction;
use bpc_typecheck::Ty;

pub(crate) fn is_sdot(function: &MirFunction) -> bool {
    let name = function.name.to_ascii_lowercase();
    let hint = name.contains("quant") || name.contains("sdot") || name.contains("dot");
    if !hint || pointer_count(function) < 3 {
        return false;
    }
    let mut eight_bit = 0usize;
    for param in &function.params {
        if let Some(ty) = param_ty(function, *param) {
            if let Some(Ty::Int(kind)) = pointee(&ty) {
                if kind.bits() == 8 {
                    eight_bit += 1;
                }
            }
        }
    }
    eight_bit >= 2
}

pub(crate) fn is_coop(function: &MirFunction) -> bool {
    let name = function.name.to_ascii_lowercase();
    let hint = name.contains("matmul")
        || name.contains("gemm")
        || name.contains("coop")
        || name.contains("wmma");
    hint && pointer_count(function) >= 3
}

fn pointer_count(function: &MirFunction) -> usize {
    function
        .params
        .iter()
        .filter(|param| param_ty(function, **param).is_some_and(|ty| pointee(&ty).is_some()))
        .count()
}

fn param_ty(function: &MirFunction, param: bpc_mir::MirVReg) -> Option<Ty> {
    let index = vreg_id(param).ok()?;
    let idx = usize::try_from(index).ok()?;
    function.vregs.get(idx).map(|info| info.ty.clone())
}

fn pointer_params(function: &MirFunction) -> Vec<usize> {
    let mut out = Vec::new();
    for param in &function.params {
        if param_ty(function, *param).is_some_and(|ty| pointee(&ty).is_some()) {
            if let Ok(index) = vreg_id(*param) {
                out.push(index as usize);
            }
        }
    }
    out
}

fn scalar_param(function: &MirFunction) -> Result<Ty, BackendError> {
    for param in &function.params {
        let Some(ty) = param_ty(function, *param) else {
            continue;
        };
        if pointee(&ty).is_none() {
            return Ok(ty);
        }
    }
    Err(BackendError::new(
        "quantized dot kernel requires a scalar element count",
    ))
}

fn buffer_var(em: &mut Emitter, tt: &mut TypeTable, elem: u32, stride: u32) -> (u32, u32) {
    let array = tt.runtime_array(em, elem, stride);
    let block = tt.block_struct(em, &[(array, 0)]);
    let block_ptr = tt.pointer(em, STORAGE_STORAGE_BUFFER, block);
    let var = em.id();
    em.global_inst(OP_VARIABLE, &[block_ptr, var, STORAGE_STORAGE_BUFFER]);
    let elem_ptr = tt.pointer(em, STORAGE_STORAGE_BUFFER, elem);
    (var, elem_ptr)
}

pub(crate) fn emit_sdot(
    em: &mut Emitter,
    tt: &mut TypeTable,
    function: &MirFunction,
    entry_id: u32,
) -> Result<(), BackendError> {
    em.capability(CAP_SHADER);
    em.capability(CAP_DOT_PACKED);
    em.capability(CAP_DOT_PRODUCT);
    em.extension("SPV_KHR_integer_dot_product");
    if pointer_params(function).len() < 3 {
        return Err(BackendError::new(
            "quantized dot kernel needs three buffer parameters",
        ));
    }
    let count_ty = scalar_param(function)?;
    let Ty::Int(kind) = count_ty else {
        return Err(BackendError::new(
            "quantized dot kernel count must be an integer",
        ));
    };
    let i32_ty = tt.int(em, 32, true);
    let count_spv = tt.int(em, kind.bits(), kind.is_signed());
    let (var_a, word_ptr) = buffer_var(em, tt, i32_ty, 4);
    let (var_b, _) = buffer_var(em, tt, i32_ty, 4);
    let (var_c, _) = buffer_var(em, tt, i32_ty, 4);
    let pc_block = tt.block_struct(em, &[(count_spv, 0)]);
    let pc_ptr_ty = tt.pointer(em, STORAGE_PUSH_CONSTANT, pc_block);
    let pc_var = em.id();
    em.global_inst(OP_VARIABLE, &[pc_ptr_ty, pc_var, STORAGE_PUSH_CONSTANT]);
    let interface = [var_a, var_b, var_c, pc_var];
    em.entry_point(entry_id, &function.name, &interface);
    em.execution_mode(entry_id, MODE_LOCAL_SIZE, &[64, 1, 1]);
    let args = SdotArgs {
        entry_id,
        count_bits: kind.bits(),
        count_signed: kind.is_signed(),
        count_spv,
        pc_var,
        var_a,
        var_b,
        var_c,
        word_ptr,
        i32_ty,
    };
    emit_sdot_body(em, tt, &args);
    Ok(())
}

struct SdotArgs {
    entry_id: u32,
    count_bits: u32,
    count_signed: bool,
    count_spv: u32,
    pc_var: u32,
    var_a: u32,
    var_b: u32,
    var_c: u32,
    word_ptr: u32,
    i32_ty: u32,
}

fn emit_sdot_body(em: &mut Emitter, tt: &mut TypeTable, a: &SdotArgs) {
    let void_ty = tt.void(em);
    let fn_ty = tt.function_void(em);
    let bool_ty = tt.bool_ty(em);
    let entry_label = em.id();
    let loop_label = em.id();
    let body_label = em.id();
    let cont_label = em.id();
    let merge_label = em.id();
    let zero_count = tt.const_int(em, a.count_spv, a.count_bits, 0);
    let one_count = tt.const_int(em, a.count_spv, a.count_bits, 1);
    let two_count = tt.const_int(em, a.count_spv, a.count_bits, 2);
    let zero_u32 = tt.const_u32(em, 0);
    let arg_ptr_ty = tt.pointer(em, STORAGE_PUSH_CONSTANT, a.count_spv);
    let ptr_count_fn = tt.pointer(em, STORAGE_FUNCTION, a.count_spv);
    let i_var = em.id();
    let limit_var = em.id();
    em.fn_inst(OP_FUNCTION, &[void_ty, a.entry_id, 0, fn_ty]);
    em.fn_inst(OP_LABEL, &[entry_label]);
    em.fn_inst(OP_VARIABLE, &[ptr_count_fn, i_var, STORAGE_FUNCTION, zero_count]);
    em.fn_inst(OP_VARIABLE, &[ptr_count_fn, limit_var, STORAGE_FUNCTION, zero_count]);
    let arg_ptr = em.id();
    em.fn_inst(OP_ACCESS_CHAIN, &[arg_ptr_ty, arg_ptr, a.pc_var, zero_u32]);
    let count_id = em.id();
    em.fn_inst(OP_LOAD, &[a.count_spv, count_id, arg_ptr]);
    let limit_id = em.id();
    em.fn_inst(OP_SHIFT_RIGHT_LOGICAL, &[a.count_spv, limit_id, count_id, two_count]);
    em.fn_inst(OP_STORE, &[limit_var, limit_id]);
    em.fn_inst(OP_BRANCH, &[loop_label]);
    em.fn_inst(OP_LABEL, &[loop_label]);
    em.fn_inst(OP_LOOP_MERGE, &[merge_label, cont_label, LOOP_CONTROL_NONE]);
    let i_val = em.id();
    em.fn_inst(OP_LOAD, &[a.count_spv, i_val, i_var]);
    let limit_val = em.id();
    em.fn_inst(OP_LOAD, &[a.count_spv, limit_val, limit_var]);
    let cmp_op = if a.count_signed { OP_S_LESS_THAN } else { OP_U_LESS_THAN };
    let cond = em.id();
    em.fn_inst(cmp_op, &[bool_ty, cond, i_val, limit_val]);
    em.fn_inst(OP_BRANCH_CONDITIONAL, &[cond, body_label, merge_label]);
    em.fn_inst(OP_LABEL, &[body_label]);
    let idx_a = em.id();
    em.fn_inst(OP_ACCESS_CHAIN, &[a.word_ptr, idx_a, a.var_a, zero_u32, i_val]);
    let va = em.id();
    em.fn_inst(OP_LOAD, &[a.i32_ty, va, idx_a]);
    let idx_b = em.id();
    em.fn_inst(OP_ACCESS_CHAIN, &[a.word_ptr, idx_b, a.var_b, zero_u32, i_val]);
    let vb = em.id();
    em.fn_inst(OP_LOAD, &[a.i32_ty, vb, idx_b]);
    let dot = em.id();
    em.fn_inst(OP_S_DOT, &[a.i32_ty, dot, va, vb, PACKED_VECTOR_4X8]);
    let idx_c = em.id();
    em.fn_inst(OP_ACCESS_CHAIN, &[a.word_ptr, idx_c, a.var_c, zero_u32, i_val]);
    em.fn_inst(OP_STORE, &[idx_c, dot]);
    em.fn_inst(OP_BRANCH, &[cont_label]);
    em.fn_inst(OP_LABEL, &[cont_label]);
    let i_cur = em.id();
    em.fn_inst(OP_LOAD, &[a.count_spv, i_cur, i_var]);
    let i_next = em.id();
    em.fn_inst(OP_I_ADD, &[a.count_spv, i_next, i_cur, one_count]);
    em.fn_inst(OP_STORE, &[i_var, i_next]);
    em.fn_inst(OP_BRANCH, &[loop_label]);
    em.fn_inst(OP_LABEL, &[merge_label]);
    em.fn_inst(OP_RETURN, &[]);
    em.fn_inst(OP_FUNCTION_END, &[]);
}

fn coop_type(
    em: &mut Emitter,
    component: u32,
    scope: u32,
    rows: u32,
    cols: u32,
    usage: u32,
) -> u32 {
    let id = em.id();
    em.type_inst(OP_TYPE_COOPERATIVE_MATRIX, &[id, component, scope, rows, cols, usage]);
    id
}

pub(crate) fn emit_coop(
    em: &mut Emitter,
    tt: &mut TypeTable,
    function: &MirFunction,
    entry_id: u32,
) -> Result<(), BackendError> {
    em.capability(CAP_SHADER);
    em.capability(CAP_COOP_MATRIX);
    em.extension("SPV_KHR_cooperative_matrix");
    if pointer_params(function).len() < 3 {
        return Err(BackendError::new(
            "cooperative matrix kernel needs three buffer parameters",
        ));
    }
    let f16_ty = tt.float(em, 16);
    let f32_ty = tt.float(em, 32);
    tt.ensure_storage_bits(em, 16);
    let (var_a, ptr_f16) = buffer_var(em, tt, f16_ty, 2);
    let (var_b, _) = buffer_var(em, tt, f16_ty, 2);
    let (var_c, ptr_f32) = buffer_var(em, tt, f32_ty, 4);
    let zero = tt.const_u32(em, 0);
    let scope = tt.const_u32(em, 3);
    let rows = tt.const_u32(em, 16);
    let cols = tt.const_u32(em, 16);
    let use_a = tt.const_u32(em, COOP_USE_A);
    let use_b = tt.const_u32(em, COOP_USE_B);
    let use_acc = tt.const_u32(em, COOP_USE_ACC);
    let layout = tt.const_u32(em, COOP_LAYOUT_ROW_MAJOR);
    let stride = tt.const_u32(em, 16);
    let mat_a = coop_type(em, f16_ty, scope, rows, cols, use_a);
    let mat_b = coop_type(em, f16_ty, scope, rows, cols, use_b);
    let mat_acc = coop_type(em, f32_ty, scope, rows, cols, use_acc);
    let interface = [var_a, var_b, var_c];
    em.entry_point(entry_id, &function.name, &interface);
    em.execution_mode(entry_id, MODE_LOCAL_SIZE, &[16, 16, 1]);
    let void_ty = tt.void(em);
    let fn_ty = tt.function_void(em);
    let label = em.id();
    em.fn_inst(OP_FUNCTION, &[void_ty, entry_id, 0, fn_ty]);
    em.fn_inst(OP_LABEL, &[label]);
    let ptr_a = em.id();
    em.fn_inst(OP_ACCESS_CHAIN, &[ptr_f16, ptr_a, var_a, zero, zero]);
    let m_a = em.id();
    em.fn_inst(OP_COOP_MATRIX_LOAD, &[mat_a, m_a, ptr_a, layout, stride]);
    let ptr_b = em.id();
    em.fn_inst(OP_ACCESS_CHAIN, &[ptr_f16, ptr_b, var_b, zero, zero]);
    let m_b = em.id();
    em.fn_inst(OP_COOP_MATRIX_LOAD, &[mat_b, m_b, ptr_b, layout, stride]);
    let ptr_c = em.id();
    em.fn_inst(OP_ACCESS_CHAIN, &[ptr_f32, ptr_c, var_c, zero, zero]);
    let m_c = em.id();
    em.fn_inst(OP_COOP_MATRIX_LOAD, &[mat_acc, m_c, ptr_c, layout, stride]);
    let m_r = em.id();
    em.fn_inst(OP_COOP_MATRIX_MUL_ADD, &[mat_acc, m_r, m_a, m_b, m_c]);
    em.fn_inst(OP_COOP_MATRIX_STORE, &[ptr_c, m_r, layout, stride]);
    em.fn_inst(OP_RETURN, &[]);
    em.fn_inst(OP_FUNCTION_END, &[]);
    Ok(())
}
