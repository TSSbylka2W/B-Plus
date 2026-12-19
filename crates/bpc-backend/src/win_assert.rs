use crate::imports::Imports;
use crate::x64::{Assembler, Cond, Reg};

pub fn assert(asm: &mut Assembler, imports: &Imports) {
    let ok = asm.label();
    asm.test(Reg::Rcx, Reg::Rcx);
    asm.jump_if(Cond::NotEqual, ok);
    asm.mov_imm64(Reg::Rcx, 1);
    asm.call_import(imports.exit_process);
    asm.bind(ok);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}
