use crate::error::BackendError;
use crate::ptx::analysis::ElementwiseKind;
use bpc_mir::MirFunction;
use std::fmt::Write;

pub(crate) fn emit(function: &MirFunction, kind: ElementwiseKind) -> Result<String, BackendError> {
    let arity = param_arity(kind);
    if function.params.len() < arity {
        return Err(BackendError::new(format!(
            "kernel `{}` has an unexpected parameter count",
            function.name
        )));
    }
    let mut text = String::new();
    write_header(&mut text, function, kind);
    write_prologue(&mut text, kind);
    write_vector_loop(&mut text, kind);
    write_tail(&mut text, kind);
    text.push_str("    ret;\n}\n");
    Ok(text)
}

fn param_arity(kind: ElementwiseKind) -> usize {
    match kind {
        ElementwiseKind::Copy => 3,
        _ => 4,
    }
}

fn write_header(text: &mut String, function: &MirFunction, kind: ElementwiseKind) {
    if kind == ElementwiseKind::Copy {
        let _ = writeln!(
            text,
            ".visible .entry {}(.param .u64 p_a, .param .u64 p_out, .param .u64 p_n) {{",
            function.name
        );
    } else {
        let _ = writeln!(
            text,
            ".visible .entry {}(.param .u64 p_a, .param .u64 p_b, .param .u64 p_out, .param .u64 p_n) {{",
            function.name
        );
    }
    text.push_str("    .reg .b32 %tid, %ctaid, %ntid, %nctaid, %gtid, %nthreads;\n");
    text.push_str("    .reg .b64 %a, %b, %out, %n, %i, %stride, %off, %aa, %ab, %ao, %lim, %tail;\n");
    text.push_str("    .reg .f32 %x<4>, %y<4>, %z<4>, %zero, %one, %v, %w, %u, %s, %d;\n");
    text.push_str("    .reg .pred %p;\n");
}

fn write_prologue(text: &mut String, kind: ElementwiseKind) {
    let _ = writeln!(text, "    ld.param.u64 %a, [p_a];");
    if kind == ElementwiseKind::Copy {
        let _ = writeln!(text, "    ld.param.u64 %out, [p_out];");
        let _ = writeln!(text, "    ld.param.u64 %n, [p_n];");
    } else {
        let _ = writeln!(text, "    ld.param.u64 %b, [p_b];");
        let _ = writeln!(text, "    ld.param.u64 %out, [p_out];");
        let _ = writeln!(text, "    ld.param.u64 %n, [p_n];");
    }
    let mut lines = String::new();
    let _ = writeln!(lines, "    mov.u32 %tid, %tid.x;");
    let _ = writeln!(lines, "    mov.u32 %ctaid, %ctaid.x;");
    let _ = writeln!(lines, "    mov.u32 %ntid, %ntid.x;");
    let _ = writeln!(lines, "    mov.u32 %nctaid, %nctaid.x;");
    let _ = writeln!(lines, "    mad.lo.u32 %gtid, %ctaid, %ntid, %tid;");
    let _ = writeln!(lines, "    mul.lo.u32 %nthreads, %nctaid, %ntid;");
    let _ = writeln!(lines, "    cvt.u64.u32 %i, %gtid;");
    let _ = writeln!(lines, "    shl.b64 %i, %i, 2;");
    let _ = writeln!(lines, "    cvt.u64.u32 %stride, %nthreads;");
    let _ = writeln!(lines, "    shl.b64 %stride, %stride, 2;");
    let _ = writeln!(lines, "    mov.f32 %zero, 0f00000000;");
    let _ = writeln!(lines, "    mov.f32 %one, 0f3F800000;");
    let _ = writeln!(lines, "    bra Lcheck;");
    text.push_str(&lines);
}

fn vector_op(kind: ElementwiseKind, lane: usize) -> String {
    let mut out = String::new();
    match kind {
        ElementwiseKind::Copy => {
            let _ = writeln!(out, "    mov.f32 %z{lane}, %x{lane};");
        }
        ElementwiseKind::Add => {
            let _ = writeln!(out, "    add.f32 %z{lane}, %x{lane}, %y{lane};");
        }
        ElementwiseKind::Sub => {
            let _ = writeln!(out, "    sub.f32 %z{lane}, %x{lane}, %y{lane};");
        }
        ElementwiseKind::Mul => {
            let _ = writeln!(out, "    mul.f32 %z{lane}, %x{lane}, %y{lane};");
        }
        ElementwiseKind::BiasRelu => {
            let _ = writeln!(out, "    add.f32 %z{lane}, %x{lane}, %y{lane};");
            let _ = writeln!(out, "    max.f32 %z{lane}, %z{lane}, %zero;");
        }
        ElementwiseKind::SiluLoss => {
            let _ = writeln!(out, "    sub.f32 %d, %zero, %x{lane};");
            let _ = writeln!(out, "    add.f32 %s, %one, %d;");
            let _ = writeln!(out, "    div.rn.f32 %s, %x{lane}, %s;");
            let _ = writeln!(out, "    sub.f32 %d, %s, %y{lane};");
            let _ = writeln!(out, "    mul.f32 %z{lane}, %d, %d;");
        }
    }
    out
}

fn write_vector_loop(text: &mut String, kind: ElementwiseKind) {
    let _ = writeln!(text, "Lloop:");
    let _ = writeln!(text, "    shl.b64 %off, %i, 2;");
    let _ = writeln!(text, "    add.s64 %aa, %a, %off;");
    if kind != ElementwiseKind::Copy {
        let _ = writeln!(text, "    add.s64 %ab, %b, %off;");
    }
    let _ = writeln!(text, "    add.s64 %ao, %out, %off;");
    let _ = writeln!(text, "    ld.global.v4.f32 {{%x0, %x1, %x2, %x3}}, [%aa];");
    if kind != ElementwiseKind::Copy {
        let _ = writeln!(text, "    ld.global.v4.f32 {{%y0, %y1, %y2, %y3}}, [%ab];");
    }
    for lane in 0..4 {
        text.push_str(&vector_op(kind, lane));
    }
    let _ = writeln!(text, "    st.global.v4.f32 [%ao], {{%z0, %z1, %z2, %z3}};");
    let _ = writeln!(text, "    add.s64 %i, %i, %stride;");
    let _ = writeln!(text, "Lcheck:");
    let _ = writeln!(text, "    add.s64 %lim, %i, 4;");
    let _ = writeln!(text, "    setp.le.s64 %p, %lim, %n;");
    let _ = writeln!(text, "    @%p bra Lloop;");
}

fn scalar_op(kind: ElementwiseKind) -> &'static str {
    match kind {
        ElementwiseKind::Copy => "    mov.f32 %u, %v;\n",
        ElementwiseKind::Add => "    add.f32 %u, %v, %w;\n",
        ElementwiseKind::Sub => "    sub.f32 %u, %v, %w;\n",
        ElementwiseKind::Mul => "    mul.f32 %u, %v, %w;\n",
        ElementwiseKind::BiasRelu => {
            "    add.f32 %u, %v, %w;\n    max.f32 %u, %u, %zero;\n"
        }
        ElementwiseKind::SiluLoss => {
            "    sub.f32 %d, %zero, %v;\n    add.f32 %s, %one, %d;\n    div.rn.f32 %s, %v, %s;\n    sub.f32 %d, %s, %w;\n    mul.f32 %u, %d, %d;\n"
        }
    }
}

fn write_tail(text: &mut String, kind: ElementwiseKind) {
    let _ = writeln!(text, "    setp.ne.u32 %p, %gtid, 0;");
    let _ = writeln!(text, "    @%p bra Ldone;");
    let _ = writeln!(text, "    and.b64 %tail, %n, -4;");
    let _ = writeln!(text, "    mov.s64 %i, %tail;");
    let _ = writeln!(text, "    bra Ltailcheck;");
    let _ = writeln!(text, "Ltail:");
    let _ = writeln!(text, "    shl.b64 %off, %i, 2;");
    let _ = writeln!(text, "    add.s64 %aa, %a, %off;");
    let _ = writeln!(text, "    ld.global.f32 %v, [%aa];");
    if kind != ElementwiseKind::Copy {
        let _ = writeln!(text, "    add.s64 %ab, %b, %off;");
        let _ = writeln!(text, "    ld.global.f32 %w, [%ab];");
    }
    let _ = write!(text, "{}", scalar_op(kind));
    let _ = writeln!(text, "    add.s64 %ao, %out, %off;");
    let _ = writeln!(text, "    st.global.f32 [%ao], %u;");
    let _ = writeln!(text, "    add.s64 %i, %i, 1;");
    let _ = writeln!(text, "Ltailcheck:");
    let _ = writeln!(text, "    setp.lt.s64 %p, %i, %n;");
    let _ = writeln!(text, "    @%p bra Ltail;");
    let _ = writeln!(text, "Ldone:");
}
