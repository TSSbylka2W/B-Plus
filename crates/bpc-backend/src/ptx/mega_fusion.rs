use crate::error::BackendError;
use bpc_mir::MirFunction;
use std::fmt::Write;

pub(crate) fn emit(function: &MirFunction) -> Result<String, BackendError> {
    let mut text = String::new();
    write_header(&mut text, function);
    write_prologue(&mut text);
    write_activation(&mut text);
    write_reduction(&mut text);
    write_normalize(&mut text);
    text.push_str("    ret;\n}\n");
    Ok(text)
}

fn write_header(text: &mut String, function: &MirFunction) {
    let _ = writeln!(
        text,
        ".visible .entry {}(.param .u64 p_in, .param .u64 p_w, .param .u64 p_bias, .param .u64 p_gamma, .param .u64 p_beta, .param .u64 p_out, .param .u64 p_n, .param .u64 p_mode) {{",
        function.name
    );
    text.push_str("    .shared .align 4 .f32 smem[512];\n");
    text.push_str("    .reg .b32 %r_tid, %r_bid, %r_i, %r_n32, %r_mode, %r_bit;\n");
    text.push_str("    .reg .b32 %r_sbase, %r_saddr, %r_saddr2, %r_stride, %r_off, %r_off2;\n");
    text.push_str(
        "    .reg .b64 %rd_in, %rd_w, %rd_bias, %rd_gamma, %rd_beta, %rd_out, %rd_n, %rd_mode;\n",
    );
    text.push_str("    .reg .b64 %rd_idx, %rd_addr, %rd_tmp;\n");
    text.push_str(
        "    .reg .f32 %f_x, %f_w, %f_bias, %f_t, %f_act, %f_sum, %f_sumsq, %f_a, %f_c, %f_d, %f_e;\n",
    );
    text.push_str(
        "    .reg .f32 %f_neg, %f_den, %f_sig, %f_x2, %f_x3, %f_inner, %f_th, %f_th1, %f_half;\n",
    );
    text.push_str(
        "    .reg .f32 %f_mean, %f_var, %f_inv, %f_gamma, %f_beta, %f_delta, %f_count, %f_one, %f_zero;\n",
    );
    text.push_str("    .reg .pred %p_ok, %p_gelu, %p_rms, %p_r;\n");
}

fn write_prologue(text: &mut String) {
    text.push_str("    ld.param.u64 %rd_in, [p_in];\n    ld.param.u64 %rd_w, [p_w];\n");
    text.push_str("    ld.param.u64 %rd_bias, [p_bias];\n    ld.param.u64 %rd_gamma, [p_gamma];\n");
    text.push_str("    ld.param.u64 %rd_beta, [p_beta];\n    ld.param.u64 %rd_out, [p_out];\n");
    text.push_str("    ld.param.u64 %rd_n, [p_n];\n    ld.param.u64 %rd_mode, [p_mode];\n");
    text.push_str("    mov.u32 %r_tid, %tid.x;\n    mov.u32 %r_bid, %ctaid.x;\n");
    text.push_str("    mov.u32 %r_n32, %ntid.x;\n");
    text.push_str("    mad.lo.u32 %r_i, %r_bid, %r_n32, %r_tid;\n");
    text.push_str("    cvt.u32.u64 %r_n32, %rd_n;\n    cvt.u32.u64 %r_mode, %rd_mode;\n");
    text.push_str("    mov.f32 %f_zero, 0f00000000;\n    mov.f32 %f_one, 0f3F800000;\n");
    text.push_str("    mov.f32 %f_act, %f_zero;\n");
    text.push_str("    setp.lt.u32 %p_ok, %r_i, %r_n32;\n    @!%p_ok bra Lactdone;\n");
    text.push_str("    cvt.u64.u32 %rd_idx, %r_i;\n    shl.b64 %rd_tmp, %rd_idx, 2;\n");
    text.push_str("    add.u64 %rd_addr, %rd_in, %rd_tmp;\n    ld.global.f32 %f_x, [%rd_addr];\n");
    text.push_str("    add.u64 %rd_addr, %rd_w, %rd_tmp;\n    ld.global.f32 %f_w, [%rd_addr];\n");
    text.push_str("    add.u64 %rd_addr, %rd_bias, %rd_tmp;\n");
    text.push_str("    ld.global.f32 %f_bias, [%rd_addr];\n");
    text.push_str("    fma.rn.f32 %f_t, %f_x, %f_w, %f_bias;\n");
    text.push_str("    and.b32 %r_bit, %r_mode, 1;\n    setp.ne.u32 %p_gelu, %r_bit, 0;\n");
    text.push_str("    @%p_gelu bra Lgelu;\n");
}

fn write_activation(text: &mut String) {
    text.push_str("    mul.f32 %f_neg, %f_t, 0fBFB8AA3B;\n");
    text.push_str("    ex2.approx.f32 %f_e, %f_neg;\n    add.f32 %f_den, %f_e, %f_one;\n");
    text.push_str("    rcp.approx.f32 %f_sig, %f_den;\n    mul.f32 %f_act, %f_t, %f_sig;\n");
    text.push_str("    bra Lactdone;\nLgelu:\n");
    text.push_str("    mul.f32 %f_x2, %f_t, %f_t;\n    mul.f32 %f_x3, %f_x2, %f_t;\n");
    text.push_str("    fma.rn.f32 %f_inner, %f_x3, 0f3D372713, %f_t;\n");
    text.push_str("    mul.f32 %f_inner, %f_inner, 0f3F4C422A;\n");
    text.push_str("    tanh.approx.f32 %f_th, %f_inner;\n    add.f32 %f_th1, %f_th, %f_one;\n");
    text.push_str("    mul.f32 %f_half, %f_t, 0f3F000000;\n");
    text.push_str("    mul.f32 %f_act, %f_half, %f_th1;\nLactdone:\n");
}

fn write_reduction(text: &mut String) {
    text.push_str("    mov.f32 %f_sum, %f_act;\n    mul.f32 %f_sumsq, %f_act, %f_act;\n");
    text.push_str("    shl.b32 %r_off, %r_tid, 2;\n    mov.u32 %r_sbase, smem;\n");
    text.push_str("    add.u32 %r_saddr, %r_sbase, %r_off;\n");
    text.push_str("    st.shared.f32 [%r_saddr], %f_sum;\n");
    text.push_str("    st.shared.f32 [%r_saddr+1024], %f_sumsq;\n    bar.sync 0;\n");
    text.push_str("    mov.u32 %r_stride, 128;\nLreduce:\n");
    text.push_str("    setp.ge.u32 %p_r, %r_tid, %r_stride;\n    @%p_r bra Lreducenext;\n");
    text.push_str("    shl.b32 %r_off2, %r_stride, 2;\n");
    text.push_str("    add.u32 %r_saddr2, %r_saddr, %r_off2;\n");
    text.push_str("    ld.shared.f32 %f_a, [%r_saddr];\n    ld.shared.f32 %f_d, [%r_saddr2];\n");
    text.push_str("    add.f32 %f_a, %f_a, %f_d;\n    st.shared.f32 [%r_saddr], %f_a;\n");
    text.push_str("    ld.shared.f32 %f_c, [%r_saddr+1024];\n");
    text.push_str("    ld.shared.f32 %f_e, [%r_saddr2+1024];\n");
    text.push_str("    add.f32 %f_c, %f_c, %f_e;\n");
    text.push_str("    st.shared.f32 [%r_saddr+1024], %f_c;\nLreducenext:\n");
    text.push_str("    bar.sync 0;\n    shr.u32 %r_stride, %r_stride, 1;\n");
    text.push_str("    setp.ne.u32 %p_r, %r_stride, 0;\n    @%p_r bra Lreduce;\n");
    text.push_str("    mov.u32 %r_sbase, smem;\n    ld.shared.f32 %f_sum, [%r_sbase];\n");
    text.push_str("    ld.shared.f32 %f_sumsq, [%r_sbase+1024];\n");
}

fn write_normalize(text: &mut String) {
    text.push_str("    cvt.rn.f32.u32 %f_count, %r_n32;\n");
    text.push_str("    div.rn.f32 %f_mean, %f_sum, %f_count;\n");
    text.push_str("    div.rn.f32 %f_d, %f_sumsq, %f_count;\n");
    text.push_str("    and.b32 %r_bit, %r_mode, 2;\n    setp.ne.u32 %p_rms, %r_bit, 0;\n");
    text.push_str("    @%p_rms bra Lrms;\n    mul.f32 %f_c, %f_mean, %f_mean;\n");
    text.push_str("    sub.f32 %f_var, %f_d, %f_c;\n    max.f32 %f_var, %f_var, %f_zero;\n");
    text.push_str("    mov.f32 %f_e, 0f358637BD;\n    add.f32 %f_var, %f_var, %f_e;\n");
    text.push_str("    rsqrt.approx.f32 %f_inv, %f_var;\n    sub.f32 %f_delta, %f_act, %f_mean;\n");
    text.push_str("    bra Lnorm;\nLrms:\n    mov.f32 %f_e, 0f358637BD;\n");
    text.push_str("    add.f32 %f_d, %f_d, %f_e;\n    rsqrt.approx.f32 %f_inv, %f_d;\n");
    text.push_str("    mov.f32 %f_delta, %f_act;\nLnorm:\n    @!%p_ok bra Ldone;\n");
    text.push_str("    cvt.u64.u32 %rd_idx, %r_i;\n    shl.b64 %rd_tmp, %rd_idx, 2;\n");
    text.push_str("    add.u64 %rd_addr, %rd_gamma, %rd_tmp;\n");
    text.push_str("    ld.global.f32 %f_gamma, [%rd_addr];\n    add.u64 %rd_addr, %rd_beta, %rd_tmp;\n");
    text.push_str("    ld.global.f32 %f_beta, [%rd_addr];\n    mul.f32 %f_d, %f_delta, %f_inv;\n");
    text.push_str("    fma.rn.f32 %f_d, %f_d, %f_gamma, %f_beta;\n");
    text.push_str("    add.u64 %rd_addr, %rd_out, %rd_tmp;\n    st.global.f32 [%rd_addr], %f_d;\nLdone:\n");
}
