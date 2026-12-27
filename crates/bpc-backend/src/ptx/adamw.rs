use crate::error::BackendError;
use bpc_mir::MirFunction;
use std::fmt::Write;

pub(crate) fn emit(function: &MirFunction) -> Result<String, BackendError> {
    let mut text = String::new();
    write_header(&mut text, function);
    write_prologue(&mut text);
    write_loop(&mut text);
    text.push_str("    ret;\n}\n");
    Ok(text)
}

fn write_header(text: &mut String, function: &MirFunction) {
    let _ = writeln!(
        text,
        ".visible .entry {}(.param .u64 p_w, .param .u64 p_g, .param .u64 p_m, .param .u64 p_v, .param .u64 p_n, .param .f32 p_lr, .param .f32 p_beta1, .param .f32 p_beta2, .param .f32 p_eps, .param .f32 p_wd, .param .u32 p_step, .param .u32 p_dtype) {{",
        function.name
    );
    text.push_str("    .reg .b32 %a_tid, %a_cid, %a_ntid, %a_nctaid, %a_gtid, %a_nthreads;\n");
    text.push_str("    .reg .b32 %a_step, %a_dtype;\n");
    text.push_str(
        "    .reg .b64 %ad_w, %ad_g, %ad_m, %ad_v, %ad_n, %ad_i, %ad_stride, %ad_off, %ad_addr;\n",
    );
    text.push_str("    .reg .b16 %ah_w, %ah_g, %ah_m, %ah_v;\n");
    text.push_str(
        "    .reg .f32 %af_w, %af_g, %af_m, %af_v, %af_lr, %af_b1, %af_b2, %af_eps, %af_wd;\n",
    );
    text.push_str(
        "    .reg .f32 %af_one, %af_zero, %af_step, %af_bc1, %af_bc2, %af_lb1, %af_lb2, %af_tmp;\n",
    );
    text.push_str(
        "    .reg .f32 %af_g2, %af_mhat, %af_vhat, %af_den, %af_upd, %af_inv;\n",
    );
    text.push_str("    .reg .pred %ap_more, %ap_bf;\n");
}

fn write_prologue(text: &mut String) {
    text.push_str("    ld.param.u64 %ad_w, [p_w];\n    ld.param.u64 %ad_g, [p_g];\n");
    text.push_str("    ld.param.u64 %ad_m, [p_m];\n    ld.param.u64 %ad_v, [p_v];\n");
    text.push_str("    ld.param.u64 %ad_n, [p_n];\n    ld.param.f32 %af_lr, [p_lr];\n");
    text.push_str("    ld.param.f32 %af_b1, [p_beta1];\n    ld.param.f32 %af_b2, [p_beta2];\n");
    text.push_str("    ld.param.f32 %af_eps, [p_eps];\n    ld.param.f32 %af_wd, [p_wd];\n");
    text.push_str("    ld.param.u32 %a_step, [p_step];\n    ld.param.u32 %a_dtype, [p_dtype];\n");
    text.push_str("    mov.u32 %a_tid, %tid.x;\n    mov.u32 %a_cid, %ctaid.x;\n");
    text.push_str("    mov.u32 %a_ntid, %ntid.x;\n    mov.u32 %a_nctaid, %nctaid.x;\n");
    text.push_str("    mad.lo.u32 %a_gtid, %a_cid, %a_ntid, %a_tid;\n");
    text.push_str("    mul.lo.u32 %a_nthreads, %a_ntid, %a_nctaid;\n");
    text.push_str("    cvt.u64.u32 %ad_i, %a_gtid;\n    cvt.u64.u32 %ad_stride, %a_nthreads;\n");
    text.push_str("    mov.f32 %af_one, 0f3F800000;\n    mov.f32 %af_zero, 0f00000000;\n");
    text.push_str("    mov.f32 %af_inv, 0f3F800000;\n    cvt.rn.f32.u32 %af_step, %a_step;\n");
    text.push_str("    lg2.approx.f32 %af_lb1, %af_b1;\n    mul.f32 %af_tmp, %af_lb1, %af_step;\n");
    text.push_str("    ex2.approx.f32 %af_bc1, %af_tmp;\n    sub.f32 %af_bc1, %af_one, %af_bc1;\n");
    text.push_str("    lg2.approx.f32 %af_lb2, %af_b2;\n    mul.f32 %af_tmp, %af_lb2, %af_step;\n");
    text.push_str("    ex2.approx.f32 %af_bc2, %af_tmp;\n    sub.f32 %af_bc2, %af_one, %af_bc2;\n");
    text.push_str("    setp.ne.u32 %ap_bf, %a_dtype, 0;\n    bra aloopcheck;\n");
}

fn write_loop(text: &mut String) {
    text.push_str("aloop:\n    shl.b64 %ad_off, %ad_i, 1;\n");
    text.push_str("    add.s64 %ad_addr, %ad_w, %ad_off;\n    ld.global.b16 %ah_w, [%ad_addr];\n");
    text.push_str("    add.s64 %ad_addr, %ad_g, %ad_off;\n    ld.global.b16 %ah_g, [%ad_addr];\n");
    text.push_str("    add.s64 %ad_addr, %ad_m, %ad_off;\n    ld.global.b16 %ah_m, [%ad_addr];\n");
    text.push_str("    add.s64 %ad_addr, %ad_v, %ad_off;\n    ld.global.b16 %ah_v, [%ad_addr];\n");
    text.push_str("    @%ap_bf bra aloadbf;\n");
    text.push_str("    cvt.f32.f16 %af_w, %ah_w;\n    cvt.f32.f16 %af_g, %ah_g;\n");
    text.push_str("    cvt.f32.f16 %af_m, %ah_m;\n    cvt.f32.f16 %af_v, %ah_v;\n    bra aloaded;\n");
    text.push_str("aloadbf:\n    cvt.f32.bf16 %af_w, %ah_w;\n    cvt.f32.bf16 %af_g, %ah_g;\n");
    text.push_str("    cvt.f32.bf16 %af_m, %ah_m;\n    cvt.f32.bf16 %af_v, %ah_v;\naloaded:\n");
    text.push_str("    mul.f32 %af_g2, %af_g, %af_g;\n    sub.f32 %af_tmp, %af_one, %af_b1;\n");
    text.push_str("    mul.f32 %af_tmp, %af_tmp, %af_g;\n    fma.rn.f32 %af_m, %af_b1, %af_m, %af_tmp;\n");
    text.push_str("    sub.f32 %af_tmp, %af_one, %af_b2;\n    mul.f32 %af_tmp, %af_tmp, %af_g2;\n");
    text.push_str("    fma.rn.f32 %af_v, %af_b2, %af_v, %af_tmp;\n");
    text.push_str("    div.rn.f32 %af_mhat, %af_m, %af_bc1;\n");
    text.push_str("    div.rn.f32 %af_vhat, %af_v, %af_bc2;\n    sqrt.rn.f32 %af_den, %af_vhat;\n");
    text.push_str("    add.f32 %af_den, %af_den, %af_eps;\n    div.rn.f32 %af_upd, %af_mhat, %af_den;\n");
    text.push_str("    fma.rn.f32 %af_upd, %af_wd, %af_w, %af_upd;\n");
    text.push_str("    mul.f32 %af_upd, %af_upd, %af_lr;\n    sub.f32 %af_w, %af_w, %af_upd;\n");
    text.push_str("    @%ap_bf bra astorebf;\n");
    text.push_str("    cvt.rn.f16.f32 %ah_w, %af_w;\n    cvt.rn.f16.f32 %ah_m, %af_m;\n");
    text.push_str("    cvt.rn.f16.f32 %ah_v, %af_v;\n    bra astore;\n");
    text.push_str("astorebf:\n    cvt.rn.bf16.f32 %ah_w, %af_w;\n    cvt.rn.bf16.f32 %ah_m, %af_m;\n");
    text.push_str("    cvt.rn.bf16.f32 %ah_v, %af_v;\nastore:\n");
    text.push_str("    add.s64 %ad_addr, %ad_w, %ad_off;\n    st.global.b16 [%ad_addr], %ah_w;\n");
    text.push_str("    add.s64 %ad_addr, %ad_m, %ad_off;\n    st.global.b16 [%ad_addr], %ah_m;\n");
    text.push_str("    add.s64 %ad_addr, %ad_v, %ad_off;\n    st.global.b16 [%ad_addr], %ah_v;\n");
    text.push_str("    add.s64 %ad_i, %ad_i, %ad_stride;\naloopcheck:\n");
    text.push_str("    setp.lt.s64 %ap_more, %ad_i, %ad_n;\n    @%ap_more bra aloop;\n");
}
