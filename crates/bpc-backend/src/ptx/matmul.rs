use crate::error::BackendError;
use bpc_mir::MirFunction;
use std::fmt::Write;

pub(crate) fn emit(function: &MirFunction) -> Result<String, BackendError> {
    if function.params.len() < 4 {
        return Err(BackendError::new(format!(
            "kernel `{}` has an unexpected parameter count",
            function.name
        )));
    }
    let mut text = String::new();
    write_header(&mut text, function);
    write_prefetch(&mut text);
    write_loop(&mut text);
    write_store(&mut text);
    Ok(text)
}

fn write_header(text: &mut String, function: &MirFunction) {
    let _ = writeln!(
        text,
        ".visible .entry {}(.param .u64 p_a, .param .u64 p_b, .param .u64 p_c, .param .u64 p_n) {{",
        function.name
    );
    text.push_str("    .shared .align 16 .f32 As[640];\n");
    text.push_str("    .shared .align 16 .f32 Bs[640];\n");
    text.push_str("    .shared .align 16 .b16 Ah[384];\n");
    text.push_str("    .shared .align 16 .b16 Bh[384];\n");
    text.push_str(
        "    .reg .b32 %r_tx, %r_t, %r_bx, %r_by, %r_by16, %r_bx16, %r_n32, %r_kcur, %r_knext;\n",
    );
    text.push_str(
        "    .reg .b32 %r_buf, %r_nbuf, %r_lrow, %r_lcol, %r_rowg, %r_colg, %r_tmp, %r_sz;\n",
    );
    text.push_str(
        "    .reg .b32 %r_soff, %r_sbase, %r_saddr, %r_idx, %r_row, %r_col, %r_hoff;\n",
    );
    text.push_str("    .reg .b32 %r_srow, %r_scol, %r_a<4>, %r_b<4>;\n");
    text.push_str(
        "    .reg .b64 %rd_a, %rd_b, %rd_c, %rd_n, %rd_addr, %rd_tmp, %rd_row, %rd_col;\n",
    );
    text.push_str("    .reg .f32 %f_acc<8>, %f_val;\n");
    text.push_str("    .reg .b16 %h_val;\n");
    text.push_str("    .reg .pred %p_ok, %p_row, %p_col, %p_done, %p_more, %p_conv;\n");
    text.push_str("    ld.param.u64 %rd_a, [p_a];\n    ld.param.u64 %rd_b, [p_b];\n");
    text.push_str("    ld.param.u64 %rd_c, [p_c];\n    ld.param.u64 %rd_n, [p_n];\n");
    text.push_str("    mov.u32 %r_tx, %tid.x;\n    and.b32 %r_t, %r_tx, 31;\n");
    text.push_str("    mov.u32 %r_bx, %ctaid.x;\n    mov.u32 %r_by, %ctaid.y;\n");
    text.push_str("    shl.b32 %r_by16, %r_by, 4;\n    shl.b32 %r_bx16, %r_bx, 4;\n");
    text.push_str("    cvt.u32.u64 %r_n32, %rd_n;\n");
    for acc in 0..8 {
        let _ = writeln!(text, "    mov.f32 %f_acc{acc}, 0f00000000;");
    }
}

fn write_prefetch(text: &mut String) {
    text.push_str("    mov.u32 %r_kcur, 0;\n    mov.u32 %r_buf, 0;\n");
    write_tile_copy(text, "%rd_a", "As", "%r_by16", "%r_kcur", "%r_buf");
    write_tile_copy(text, "%rd_b", "Bs", "%r_kcur", "%r_bx16", "%r_buf");
    text.push_str("    cp.async.commit_group;\n    mov.u32 %r_knext, 16;\n");
}

fn write_tile_copy(
    text: &mut String,
    base: &str,
    shared: &str,
    row_base: &str,
    col_base: &str,
    buf_reg: &str,
) {
    text.push_str("    shr.u32 %r_lrow, %r_t, 1;\n");
    text.push_str("    and.b32 %r_lcol, %r_t, 1;\n    shl.b32 %r_lcol, %r_lcol, 3;\n");
    for chunk in 0..2 {
        let _ = writeln!(text, "    add.u32 %r_rowg, {row_base}, %r_lrow;");
        let _ = writeln!(text, "    add.u32 %r_colg, {col_base}, %r_lcol;");
        if chunk == 1 {
            text.push_str("    add.u32 %r_colg, %r_colg, 4;\n");
        }
        text.push_str("    cvt.u64.u32 %rd_row, %r_rowg;\n");
        text.push_str("    cvt.u64.u32 %rd_col, %r_colg;\n");
        text.push_str("    mul.lo.u64 %rd_tmp, %rd_row, %rd_n;\n");
        text.push_str("    add.u64 %rd_tmp, %rd_tmp, %rd_col;\n");
        text.push_str("    shl.b64 %rd_tmp, %rd_tmp, 2;\n");
        let _ = writeln!(text, "    add.u64 %rd_addr, {base}, %rd_tmp;");
        text.push_str("    setp.lt.u32 %p_row, %r_rowg, %r_n32;\n");
        text.push_str("    add.u32 %r_tmp, %r_colg, 4;\n");
        text.push_str("    setp.le.u32 %p_col, %r_tmp, %r_n32;\n");
        text.push_str("    and.pred %p_ok, %p_row, %p_col;\n");
        text.push_str("    selp.u32 %r_sz, 16, 0, %p_ok;\n");
        let _ = writeln!(text, "    mul.lo.u32 %r_soff, {buf_reg}, 320;");
        text.push_str("    mad.lo.u32 %r_soff, %r_lrow, 20, %r_soff;\n");
        text.push_str("    add.u32 %r_soff, %r_soff, %r_lcol;\n");
        if chunk == 1 {
            text.push_str("    add.u32 %r_soff, %r_soff, 4;\n");
        }
        text.push_str("    shl.b32 %r_soff, %r_soff, 2;\n");
        let _ = writeln!(text, "    mov.u32 %r_sbase, {shared};");
        text.push_str("    add.u32 %r_saddr, %r_sbase, %r_soff;\n");
        text.push_str(
            "    cp.async.ca.shared.global [%r_saddr], [%rd_addr], 16, %r_sz;\n",
        );
    }
}

fn write_loop(text: &mut String) {
    text.push_str("Lmloop:\n");
    text.push_str("    setp.ge.u32 %p_done, %r_kcur, %r_n32;\n");
    text.push_str("    @%p_done bra Lmstore;\n");
    text.push_str("    xor.b32 %r_nbuf, %r_buf, 1;\n");
    text.push_str("    setp.lt.u32 %p_more, %r_knext, %r_n32;\n");
    text.push_str("    @!%p_more bra Lmwaitlast;\n");
    write_tile_copy(text, "%rd_a", "As", "%r_by16", "%r_knext", "%r_nbuf");
    write_tile_copy(text, "%rd_b", "Bs", "%r_knext", "%r_bx16", "%r_nbuf");
    text.push_str("    cp.async.commit_group;\n    cp.async.wait_group 1;\n");
    text.push_str("    bra Lmready;\n");
    text.push_str("Lmwaitlast:\n    cp.async.wait_group 0;\n");
    text.push_str("Lmready:\n    bar.sync 0;\n");
    write_convert(text);
    text.push_str("    bar.sync 0;\n");
    write_mma(text);
    text.push_str("    bar.sync 0;\n");
    text.push_str("    mov.u32 %r_buf, %r_nbuf;\n");
    text.push_str("    mov.u32 %r_kcur, %r_knext;\n");
    text.push_str("    add.u32 %r_knext, %r_kcur, 16;\n");
    text.push_str("    bra Lmloop;\n");
}

fn write_convert(text: &mut String) {
    text.push_str("    mov.u32 %r_idx, %r_t;\n");
    text.push_str("Lconvert:\n");
    text.push_str("    setp.ge.u32 %p_conv, %r_idx, 256;\n");
    text.push_str("    @%p_conv bra Lconvdone;\n");
    text.push_str("    shr.u32 %r_row, %r_idx, 4;\n");
    text.push_str("    and.b32 %r_col, %r_idx, 15;\n");
    text.push_str("    mul.lo.u32 %r_soff, %r_buf, 320;\n");
    text.push_str("    mad.lo.u32 %r_soff, %r_row, 20, %r_soff;\n");
    text.push_str("    add.u32 %r_soff, %r_soff, %r_col;\n");
    text.push_str("    shl.b32 %r_soff, %r_soff, 2;\n");
    text.push_str("    mad.lo.u32 %r_hoff, %r_row, 24, %r_col;\n");
    text.push_str("    shl.b32 %r_hoff, %r_hoff, 1;\n");
    for shared in ["As", "Bs"] {
        let half = if shared == "As" { "Ah" } else { "Bh" };
        let _ = writeln!(text, "    mov.u32 %r_sbase, {shared};");
        text.push_str("    add.u32 %r_saddr, %r_sbase, %r_soff;\n");
        text.push_str("    ld.shared.f32 %f_val, [%r_saddr];\n");
        text.push_str("    cvt.rn.f16.f32 %h_val, %f_val;\n");
        let _ = writeln!(text, "    mov.u32 %r_sbase, {half};");
        text.push_str("    add.u32 %r_saddr, %r_sbase, %r_hoff;\n");
        text.push_str("    st.shared.b16 [%r_saddr], %h_val;\n");
    }
    text.push_str("    add.u32 %r_idx, %r_idx, 32;\n    bra Lconvert;\n");
    text.push_str("Lconvdone:\n");
}

fn write_mma(text: &mut String) {
    text.push_str("    and.b32 %r_row, %r_t, 15;\n");
    text.push_str("    shr.u32 %r_col, %r_t, 4;\n");
    text.push_str("    shl.b32 %r_col, %r_col, 3;\n");
    text.push_str("    mad.lo.u32 %r_hoff, %r_row, 24, %r_col;\n");
    text.push_str("    shl.b32 %r_hoff, %r_hoff, 1;\n");
    text.push_str("    mov.u32 %r_sbase, Ah;\n");
    text.push_str("    add.u32 %r_saddr, %r_sbase, %r_hoff;\n");
    text.push_str(
        "    ldmatrix.sync.aligned.x4.m8n8.shared.b16 {%r_a0, %r_a1, %r_a2, %r_a3}, [%r_saddr];\n",
    );
    text.push_str("    mov.u32 %r_sbase, Bh;\n");
    text.push_str("    add.u32 %r_saddr, %r_sbase, %r_hoff;\n");
    text.push_str(
        "    ldmatrix.sync.aligned.x4.trans.m8n8.shared.b16 {%r_b0, %r_b1, %r_b2, %r_b3}, [%r_saddr];\n",
    );
    text.push_str(
        "    mma.sync.aligned.m16n8k16.row.col.f32.f16.f16.f32 {%f_acc0, %f_acc1, %f_acc2, %f_acc3}, {%r_a0, %r_a1, %r_a2, %r_a3}, {%r_b0, %r_b1}, {%f_acc0, %f_acc1, %f_acc2, %f_acc3};\n",
    );
    text.push_str(
        "    mma.sync.aligned.m16n8k16.row.col.f32.f16.f16.f32 {%f_acc4, %f_acc5, %f_acc6, %f_acc7}, {%r_a0, %r_a1, %r_a2, %r_a3}, {%r_b2, %r_b3}, {%f_acc4, %f_acc5, %f_acc6, %f_acc7};\n",
    );
}

fn write_store(text: &mut String) {
    text.push_str("Lmstore:\n");
    text.push_str("    shr.u32 %r_row, %r_t, 2;\n");
    text.push_str("    add.u32 %r_row, %r_by16, %r_row;\n");
    text.push_str("    and.b32 %r_col, %r_t, 3;\n");
    text.push_str("    shl.b32 %r_col, %r_col, 1;\n");
    text.push_str("    add.u32 %r_col, %r_bx16, %r_col;\n");
    let stores: [(&str, u32, u32); 8] = [
        ("%f_acc0", 0, 0),
        ("%f_acc1", 0, 1),
        ("%f_acc2", 8, 0),
        ("%f_acc3", 8, 1),
        ("%f_acc4", 0, 8),
        ("%f_acc5", 0, 9),
        ("%f_acc6", 8, 8),
        ("%f_acc7", 8, 9),
    ];
    for (index, (register, row_delta, col_delta)) in stores.iter().enumerate() {
        write_store_one(text, *register, *row_delta, *col_delta, index);
    }
    text.push_str("    ret;\n}\n");
}

fn write_store_one(
    text: &mut String,
    register: &str,
    row_delta: u32,
    col_delta: u32,
    index: usize,
) {
    if row_delta > 0 {
        let _ = writeln!(text, "    add.u32 %r_srow, %r_row, {row_delta};");
    } else {
        text.push_str("    mov.u32 %r_srow, %r_row;\n");
    }
    if col_delta == 0 {
        text.push_str("    mov.u32 %r_scol, %r_col;\n");
    } else {
        let _ = writeln!(text, "    add.u32 %r_scol, %r_col, {col_delta};");
    }
    text.push_str("    setp.lt.u32 %p_row, %r_srow, %r_n32;\n");
    text.push_str("    setp.lt.u32 %p_col, %r_scol, %r_n32;\n");
    text.push_str("    and.pred %p_ok, %p_row, %p_col;\n");
    let _ = writeln!(text, "    @!%p_ok bra Lmskip{index};");
    text.push_str("    cvt.u64.u32 %rd_row, %r_srow;\n");
    text.push_str("    cvt.u64.u32 %rd_col, %r_scol;\n");
    text.push_str("    mul.lo.u64 %rd_tmp, %rd_row, %rd_n;\n");
    text.push_str("    add.u64 %rd_tmp, %rd_tmp, %rd_col;\n");
    text.push_str("    shl.b64 %rd_tmp, %rd_tmp, 2;\n");
    text.push_str("    add.u64 %rd_addr, %rd_c, %rd_tmp;\n");
    let _ = writeln!(text, "    st.global.f32 [%rd_addr], {register};");
    let _ = writeln!(text, "Lmskip{index}:");
}
