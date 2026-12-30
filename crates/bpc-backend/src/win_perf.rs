use crate::imports::Imports;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg, Shift};
use bpc_hir::BuiltinFunction;

const FRAME: i32 = 48;

fn prologue(asm: &mut Assembler) {
    asm.push(Reg::Rbp);
    asm.mov_reg(Reg::Rbp, Reg::Rsp);
    asm.alu_imm32(AluOp::Subtract, Reg::Rsp, FRAME);
}

fn fail(asm: &mut Assembler, label: usize) {
    asm.bind(label);
    asm.mov_imm64(Reg::Rax, u64::MAX);
    asm.leave();
    asm.ret();
}

fn load_library(asm: &mut Assembler, imports: &Imports, dll: usize, fail_label: usize) {
    asm.lea_rip(Reg::Rcx, dll);
    asm.call_import(imports.load_library);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rax);
}

fn resolve(asm: &mut Assembler, imports: &Imports, name: usize, slot: i32, fail_label: usize) {
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.lea_rip(Reg::Rdx, name);
    asm.call_import(imports.get_proc_address);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, slot), Reg::Rax);
}

pub fn emit(
    asm: &mut Assembler,
    kind: BuiltinFunction,
    layout: &mut Layout,
    imports: &Imports,
) -> bool {
    match kind {
        BuiltinFunction::TaintSliceChecked => {
            crate::perf_runtime::taint_slice_checked(asm, Reg::Rdx, Reg::R8, Reg::R9);
        }
        BuiltinFunction::MemFindPattern => {
            crate::perf_find::find_pattern(
                asm,
                Reg::Rcx,
                Reg::Rdx,
                Reg::R8,
                Reg::R9,
                layout.cpu_features(),
            );
        }
        BuiltinFunction::StrFindByte => {
            crate::perf_find_byte::find_byte(asm, Reg::Rcx, Reg::Rdx, Reg::R8);
        }
        BuiltinFunction::MemChecksum32 => {
            crate::perf_checksum::checksum32(asm, Reg::Rcx, Reg::Rdx, layout.cpu_features());
        }
        BuiltinFunction::PinCurrentThread => pin_current_thread(asm, imports, layout),
        BuiltinFunction::MonotonicMs => monotonic_ms(asm, imports, layout),
        _ => return false,
    }
    true
}

pub fn monotonic_ms(asm: &mut Assembler, imports: &Imports, layout: &mut Layout) {
    let dll = layout.string_label(asm, b"kernel32.dll\0");
    let name = layout.string_label(asm, b"GetTickCount64\0");
    let fail_label = asm.label();
    prologue(asm);
    load_library(asm, imports, dll, fail_label);
    resolve(asm, imports, name, -16, fail_label);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.call_reg(Reg::Rax);
    asm.leave();
    asm.ret();
    fail(asm, fail_label);
}

pub fn pin_current_thread(asm: &mut Assembler, imports: &Imports, layout: &mut Layout) {
    let dll = layout.string_label(asm, b"kernel32.dll\0");
    let current = layout.string_label(asm, b"GetCurrentThread\0");
    let set_mask = layout.string_label(asm, b"SetThreadAffinityMask\0");
    let fail_label = asm.label();
    prologue(asm);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 0);
    asm.jump_if(Cond::Less, fail_label);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 63);
    asm.jump_if(Cond::Above, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::Rcx);
    load_library(asm, imports, dll, fail_label);
    resolve(asm, imports, current, -16, fail_label);
    resolve(asm, imports, set_mask, -32, fail_label);
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -16));
    asm.call_reg(Reg::Rax);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::Rax);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -24));
    asm.mov_imm64(Reg::Rdx, 1);
    asm.shift_cl(Shift::Left, Reg::Rdx);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -40));
    asm.mov_reg_mem(Reg::Rax, Mem::new(Reg::Rbp, -32));
    asm.call_reg(Reg::Rax);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
    fail(asm, fail_label);
}
