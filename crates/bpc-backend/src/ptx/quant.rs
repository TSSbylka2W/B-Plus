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
    let mut t = String::new();
    let _ = writeln!(
        t,
        ".visible .entry {}(.param .u64 p_a, .param .u64 p_b, .param .u64 p_out, .param .u64 p_n) {{",
        function.name
    );
    t.push_str("    .shared .align 4 .b32 qpart[128];\n");
    t.push_str("    .reg .b32 %qt, %qi, %qstride, %qa4, %qb4, %qacc, %qoff, %qbase, %qaddr;\n");
    t.push_str("    .reg .b64 %qa, %qb, %qout, %qn, %qi64, %qoff64, %qaddr64, %qtail;\n");
    t.push_str("    .reg .pred %qp;\n");
    t.push_str("    ld.param.u64 %qa, [p_a];\n");
    t.push_str("    ld.param.u64 %qb, [p_b];\n");
    t.push_str("    ld.param.u64 %qout, [p_out];\n");
    t.push_str("    ld.param.u64 %qn, [p_n];\n");
    t.push_str("    mov.u32 %qt, %tid.x;\n");
    t.push_str("    shl.b32 %qi, %qt, 2;\n");
    t.push_str("    mov.b32 %qacc, 0;\n");
    t.push_str("    mov.u32 %qstride, 512;\n");
    write_dot_loop(&mut t);
    write_tail(&mut t);
    write_reduce(&mut t);
    t.push_str("    ret;\n}\n");
    Ok(t)
}

fn write_dot_loop(t: &mut String) {
    let _ = writeln!(t, "qloop:");
    let _ = writeln!(t, "    cvt.u64.u32 %qi64, %qi;");
    let _ = writeln!(t, "    add.s64 %qoff64, %qi64, 4;");
    let _ = writeln!(t, "    setp.gt.s64 %qp, %qoff64, %qn;");
    let _ = writeln!(t, "    @%qp bra qafter;");
    let _ = writeln!(t, "    add.s64 %qaddr64, %qa, %qi64;");
    let _ = writeln!(t, "    ld.global.u32 %qa4, [%qaddr64];");
    let _ = writeln!(t, "    add.s64 %qaddr64, %qb, %qi64;");
    let _ = writeln!(t, "    ld.global.u32 %qb4, [%qaddr64];");
    let _ = writeln!(t, "    dp4a.s32.s32 %qacc, %qa4, %qb4, %qacc;");
    let _ = writeln!(t, "    add.u32 %qi, %qi, %qstride;");
    let _ = writeln!(t, "    bra qloop;");
    let _ = writeln!(t, "qafter:");
}

fn write_tail(t: &mut String) {
    let _ = writeln!(t, "    setp.ne.u32 %qp, %qt, 0;");
    let _ = writeln!(t, "    @%qp bra qstore;");
    let _ = writeln!(t, "    and.b64 %qtail, %qn, -4;");
    let _ = writeln!(t, "    bra qtailcheck;");
    let _ = writeln!(t, "qtail:");
    let _ = writeln!(t, "    add.s64 %qaddr64, %qa, %qtail;");
    let _ = writeln!(t, "    ld.global.s8 %qa4, [%qaddr64];");
    let _ = writeln!(t, "    add.s64 %qaddr64, %qb, %qtail;");
    let _ = writeln!(t, "    ld.global.s8 %qb4, [%qaddr64];");
    let _ = writeln!(t, "    mad.lo.s32 %qacc, %qa4, %qb4, %qacc;");
    let _ = writeln!(t, "    add.s64 %qtail, %qtail, 1;");
    let _ = writeln!(t, "qtailcheck:");
    let _ = writeln!(t, "    setp.lt.s64 %qp, %qtail, %qn;");
    let _ = writeln!(t, "    @%qp bra qtail;");
    let _ = writeln!(t, "qstore:");
}

fn write_reduce(t: &mut String) {
    let _ = writeln!(t, "    shl.b32 %qoff, %qt, 2;");
    let _ = writeln!(t, "    mov.u32 %qbase, qpart;");
    let _ = writeln!(t, "    add.u32 %qaddr, %qbase, %qoff;");
    let _ = writeln!(t, "    st.shared.s32 [%qaddr], %qacc;");
    let _ = writeln!(t, "    bar.sync 0;");
    let _ = writeln!(t, "    mov.u32 %qstride, 64;");
    let _ = writeln!(t, "qred:");
    let _ = writeln!(t, "    setp.ge.u32 %qp, %qt, %qstride;");
    let _ = writeln!(t, "    @%qp bra qrednext;");
    let _ = writeln!(t, "    mov.u32 %qbase, qpart;");
    let _ = writeln!(t, "    add.u32 %qaddr, %qbase, %qoff;");
    let _ = writeln!(t, "    ld.shared.s32 %qa4, [%qaddr];");
    let _ = writeln!(t, "    shl.b32 %qoff64, %qstride, 2;");
    let _ = writeln!(t, "    add.u32 %qaddr, %qaddr, %qoff64;");
    let _ = writeln!(t, "    ld.shared.s32 %qb4, [%qaddr];");
    let _ = writeln!(t, "    add.s32 %qa4, %qa4, %qb4;");
    let _ = writeln!(t, "    mov.u32 %qbase, qpart;");
    let _ = writeln!(t, "    add.u32 %qaddr, %qbase, %qoff;");
    let _ = writeln!(t, "    st.shared.s32 [%qaddr], %qa4;");
    let _ = writeln!(t, "qrednext:");
    let _ = writeln!(t, "    bar.sync 0;");
    let _ = writeln!(t, "    shr.u32 %qstride, %qstride, 1;");
    let _ = writeln!(t, "    setp.gt.u32 %qp, %qstride, 0;");
    let _ = writeln!(t, "    @%qp bra qred;");
    let _ = writeln!(t, "    setp.ne.u32 %qp, %qt, 0;");
    let _ = writeln!(t, "    @%qp bra qdone;");
    let _ = writeln!(t, "    mov.u32 %qbase, qpart;");
    let _ = writeln!(t, "    ld.shared.s32 %qacc, [%qbase];");
    let _ = writeln!(t, "    st.global.s32 [%qout], %qacc;");
    let _ = writeln!(t, "qdone:");
}
