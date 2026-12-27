use crate::error::BackendError;
use bpc_mir::{MirFunction, MirInstr};
use bpc_parser::ast::BinaryOp;
use std::fmt::Write;

pub(crate) fn emit(function: &MirFunction) -> Result<String, BackendError> {
    if function.params.len() < 4 {
        return Err(BackendError::new(format!(
            "kernel `{}` has an unexpected parameter count",
            function.name
        )));
    }
    let lut = bitwise_lut(function);
    let mut t = String::new();
    let _ = writeln!(
        t,
        ".visible .entry {}(.param .u64 p_a, .param .u64 p_b, .param .u64 p_out, .param .u64 p_n) {{",
        function.name
    );
    t.push_str("    .reg .b32 %bt, %bc, %bn, %bgt, %bstride, %bzero, %bpop, %bpcnt, %ba<8>, %bb<8>, %bo<8>;\n");
    t.push_str("    .reg .b64 %bap, %bbp, %bop, %bnd, %bi, %bidx, %boff64, %bstr64, %baddr;\n");
    t.push_str("    .reg .pred %bp;\n");
    t.push_str("    ld.param.u64 %bap, [p_a];\n");
    t.push_str("    ld.param.u64 %bbp, [p_b];\n");
    t.push_str("    ld.param.u64 %bop, [p_out];\n");
    t.push_str("    ld.param.u64 %bnd, [p_n];\n");
    t.push_str("    mov.u32 %bt, %tid.x;\n");
    t.push_str("    mov.u32 %bc, %ctaid.x;\n");
    t.push_str("    mov.u32 %bn, %ntid.x;\n");
    t.push_str("    mov.u32 %bstride, %nctaid.x;\n");
    t.push_str("    mad.lo.u32 %bgt, %bc, %bn, %bt;\n");
    t.push_str("    mul.lo.u32 %bstride, %bstride, %bn;\n");
    t.push_str("    mov.b32 %bzero, 0;\n");
    let _ = writeln!(t, "    cvt.u64.u32 %bi, %bgt;");
    let _ = writeln!(t, "    cvt.u64.u32 %bstr64, %bstride;");
    let _ = writeln!(t, "    bra bloopcheck;");
    let _ = writeln!(t, "bloop:");
    let _ = writeln!(t, "    shl.b64 %bidx, %bi, 5;");
    let _ = writeln!(t, "    add.s64 %baddr, %bap, %bidx;");
    let _ = writeln!(t, "    ld.global.v4.u32 {{%ba0, %ba1, %ba2, %ba3}}, [%baddr];");
    let _ = writeln!(t, "    ld.global.v4.u32 {{%ba4, %ba5, %ba6, %ba7}}, [%baddr+16];");
    let _ = writeln!(t, "    add.s64 %baddr, %bbp, %bidx;");
    let _ = writeln!(t, "    ld.global.v4.u32 {{%bb0, %bb1, %bb2, %bb3}}, [%baddr];");
    let _ = writeln!(t, "    ld.global.v4.u32 {{%bb4, %bb5, %bb6, %bb7}}, [%baddr+16];");
    for lane in 0..8 {
        let _ = writeln!(
            t,
            "    lop3.b32 %bo{lane}, %ba{lane}, %bb{lane}, %bzero, 0x{lut:02x};"
        );
    }
    let _ = writeln!(t, "    mov.b32 %bpop, 0;");
    for lane in 0..8 {
        let _ = writeln!(t, "    popc.b32 %bpcnt, %bo{lane};");
        let _ = writeln!(t, "    add.u32 %bpop, %bpop, %bpcnt;");
    }
    let _ = writeln!(t, "    add.s64 %baddr, %bop, %bidx;");
    let _ = writeln!(t, "    st.global.v4.u32 [%baddr], {{%bo0, %bo1, %bo2, %bo3}};");
    let _ = writeln!(t, "    st.global.v4.u32 [%baddr+16], {{%bo4, %bo5, %bo6, %bo7}};");
    let _ = writeln!(t, "    add.s64 %bi, %bi, %bstr64;");
    let _ = writeln!(t, "bloopcheck:");
    let _ = writeln!(t, "    setp.lt.s64 %bp, %bi, %bnd;");
    let _ = writeln!(t, "    @%bp bra bloop;");
    t.push_str("    ret;\n}\n");
    Ok(t)
}

fn bitwise_lut(function: &MirFunction) -> u8 {
    for block in &function.blocks {
        for instr in &block.instrs {
            match instr {
                MirInstr::VectorBinary { op, .. } => {
                    return match op {
                        BinaryOp::BitAnd => 0xC0,
                        BinaryOp::BitOr => 0xFC,
                        BinaryOp::BitXor | BinaryOp::Add | BinaryOp::Subtract => 0x3C,
                        _ => 0x3C,
                    };
                }
                MirInstr::VectorUnary { op, .. } => {
                    if matches!(op, bpc_parser::ast::UnaryOp::Not) {
                        return 0x0F;
                    }
                }
                _ => {}
            }
        }
    }
    0x3C
}
