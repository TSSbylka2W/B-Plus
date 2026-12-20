use crate::imports::Imports;
use crate::layout::Layout;
use crate::x64::{AluOp, Assembler, Cond, Mem, Reg};

const FRAME: i32 = 160;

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

fn resolve(
    asm: &mut Assembler,
    imports: &Imports,
    dll: usize,
    name: usize,
    slot: i32,
    fail_label: usize,
) {
    asm.lea_rip(Reg::Rcx, dll);
    asm.call_import(imports.load_library);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, slot), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea_rip(Reg::Rdx, name);
    asm.call_import(imports.get_proc_address);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
}

fn validate_buffer(asm: &mut Assembler, fail_label: usize) {
    asm.alu_imm32(AluOp::Compare, Reg::R8, 0);
    asm.jump_if(Cond::LessEqual, fail_label);
    asm.alu_imm32(AluOp::Compare, Reg::R8, 1024 * 1024);
    asm.jump_if(Cond::Greater, fail_label);
}

fn validate_timeout(asm: &mut Assembler, fail_label: usize) {
    asm.alu_imm32(AluOp::Compare, Reg::R9, 0);
    asm.jump_if(Cond::LessEqual, fail_label);
    asm.alu_imm32(AluOp::Compare, Reg::R9, 600_000);
    asm.jump_if(Cond::Greater, fail_label);
}

pub fn emit(
    asm: &mut Assembler,
    imports: &Imports,
    layout: &mut Layout,
    kind: bpc_hir::BuiltinFunction,
) {
    match kind {
        bpc_hir::BuiltinFunction::RawNetOpen => open(asm, imports, layout),
        bpc_hir::BuiltinFunction::RawNetRecv => recv(asm, imports, layout),
        bpc_hir::BuiltinFunction::RawNetSend => send(asm, imports, layout),
        bpc_hir::BuiltinFunction::RawNetClose => close(asm, imports, layout),
        _ => {}
    }
}

fn open(asm: &mut Assembler, imports: &Imports, layout: &mut Layout) {
    let dll = layout.string_label(asm, b"WinDivert.dll\0");
    let name = layout.string_label(asm, b"WinDivertOpen\0");
    let filter_all = layout.string_label(asm, b"true\0");
    let filter_tcp = layout.string_label(asm, b"tcp\0");
    let filter_udp = layout.string_label(asm, b"udp\0");
    let fail_label = asm.label();
    let use_tcp = asm.label();
    let use_udp = asm.label();
    let call_open = asm.label();
    prologue(asm);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 0);
    asm.jump_if(Cond::Less, fail_label);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 2);
    asm.jump_if(Cond::Greater, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    resolve(asm, imports, dll, name, -16, fail_label);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 1);
    asm.jump_if(Cond::Equal, use_tcp);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 2);
    asm.jump_if(Cond::Equal, use_udp);
    asm.lea_rip(Reg::Rcx, filter_all);
    asm.jump(call_open);
    asm.bind(use_tcp);
    asm.lea_rip(Reg::Rcx, filter_tcp);
    asm.jump(call_open);
    asm.bind(use_udp);
    asm.lea_rip(Reg::Rcx, filter_udp);
    asm.bind(call_open);
    asm.mov_imm64(Reg::Rdx, 0);
    asm.mov_imm64(Reg::R8, 0);
    asm.mov_imm64(Reg::R9, 0);
    asm.call_reg(Reg::Rax);
    asm.alu_imm32(AluOp::Compare, Reg::Rax, -1);
    asm.jump_if(Cond::Equal, fail_label);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.leave();
    asm.ret();
    fail(asm, fail_label);
}

fn recv(asm: &mut Assembler, imports: &Imports, layout: &mut Layout) {
    let dll = layout.string_label(asm, b"WinDivert.dll\0");
    let set_param = layout.string_label(asm, b"WinDivertSetParam\0");
    let name = layout.string_label(asm, b"WinDivertRecv\0");
    let fail_label = asm.label();
    prologue(asm);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 2);
    asm.jump_if(Cond::Less, fail_label);
    validate_buffer(asm, fail_label);
    validate_timeout(asm, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::R8);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::R9);
    asm.lea_rip(Reg::Rcx, dll);
    asm.call_import(imports.load_library);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea_rip(Reg::Rdx, set_param);
    asm.call_import(imports.get_proc_address);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_reg(Reg::R10, Reg::Rax);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::Rdx, 1);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -32));
    asm.call_reg(Reg::R10);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -40));
    asm.lea_rip(Reg::Rdx, name);
    asm.call_import(imports.get_proc_address);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_reg(Reg::R10, Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -48), 0);
    zero_address(asm, -112);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -24));
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -112));
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, -48));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_reg(Reg::R10);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov32_mem(Reg::Rax, Mem::new(Reg::Rbp, -48));
    asm.leave();
    asm.ret();
    fail(asm, fail_label);
}

fn send(asm: &mut Assembler, imports: &Imports, layout: &mut Layout) {
    let dll = layout.string_label(asm, b"WinDivert.dll\0");
    let set_param = layout.string_label(asm, b"WinDivertSetParam\0");
    let name = layout.string_label(asm, b"WinDivertSend\0");
    let fail_label = asm.label();
    prologue(asm);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 2);
    asm.jump_if(Cond::Less, fail_label);
    validate_buffer(asm, fail_label);
    validate_timeout(asm, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -16), Reg::Rdx);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -24), Reg::R8);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -32), Reg::R9);
    asm.lea_rip(Reg::Rcx, dll);
    asm.call_import(imports.load_library);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -40), Reg::Rax);
    asm.mov_reg(Reg::Rcx, Reg::Rax);
    asm.lea_rip(Reg::Rdx, set_param);
    asm.call_import(imports.get_proc_address);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_reg(Reg::R10, Reg::Rax);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.mov_imm64(Reg::Rdx, 1);
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -32));
    asm.call_reg(Reg::R10);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -40));
    asm.lea_rip(Reg::Rdx, name);
    asm.call_import(imports.get_proc_address);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_reg(Reg::R10, Reg::Rax);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -48), 0);
    zero_address(asm, -112);
    asm.mov_mem_imm32(Mem::new(Reg::Rbp, -104), 0x0002_0000);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.mov_reg_mem(Reg::Rdx, Mem::new(Reg::Rbp, -16));
    asm.mov_reg_mem(Reg::R8, Mem::new(Reg::Rbp, -24));
    asm.lea(Reg::R9, Mem::new(Reg::Rbp, -112));
    asm.lea(Reg::Rax, Mem::new(Reg::Rbp, -48));
    asm.mov_mem_reg(Mem::new(Reg::Rsp, 32), Reg::Rax);
    asm.call_reg(Reg::R10);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov32_mem(Reg::Rax, Mem::new(Reg::Rbp, -48));
    asm.leave();
    asm.ret();
    fail(asm, fail_label);
}

fn close(asm: &mut Assembler, imports: &Imports, layout: &mut Layout) {
    let dll = layout.string_label(asm, b"WinDivert.dll\0");
    let name = layout.string_label(asm, b"WinDivertClose\0");
    let fail_label = asm.label();
    prologue(asm);
    asm.alu_imm32(AluOp::Compare, Reg::Rcx, 2);
    asm.jump_if(Cond::Less, fail_label);
    asm.mov_mem_reg(Mem::new(Reg::Rbp, -8), Reg::Rcx);
    resolve(asm, imports, dll, name, -16, fail_label);
    asm.mov_reg_mem(Reg::Rcx, Mem::new(Reg::Rbp, -8));
    asm.call_reg(Reg::Rax);
    asm.test(Reg::Rax, Reg::Rax);
    asm.jump_if(Cond::Equal, fail_label);
    asm.mov_imm64(Reg::Rax, 0);
    asm.leave();
    asm.ret();
    fail(asm, fail_label);
}

fn zero_address(asm: &mut Assembler, base: i32) {
    let mut offset = 0;
    while offset < 64 {
        asm.mov_mem_imm32(Mem::new(Reg::Rbp, base + offset), 0);
        offset += 4;
    }
}
