use crate::x64::{Assembler, Reg};
use bpc_hir::BuiltinFunction;

pub fn emit_io(asm: &mut Assembler, kind: BuiltinFunction, first: Reg, second: Reg) -> bool {
    match kind {
        BuiltinFunction::Cli => cli(asm),
        BuiltinFunction::Sti => sti(asm),
        BuiltinFunction::Hlt => hlt(asm),
        BuiltinFunction::Iretq => iretq(asm),
        BuiltinFunction::Inb => inb(asm, first),
        BuiltinFunction::Outb => outb(asm, first, second),
        BuiltinFunction::Lgdt => lgdt(asm, first),
        BuiltinFunction::Lidt => lidt(asm, first),
        BuiltinFunction::ReadCr0 => read_cr(asm, 0),
        BuiltinFunction::ReadCr3 => read_cr(asm, 3),
        BuiltinFunction::ReadCr4 => read_cr(asm, 4),
        BuiltinFunction::WriteCr0 => write_cr(asm, 0, first),
        BuiltinFunction::WriteCr3 => write_cr(asm, 3, first),
        BuiltinFunction::WriteCr4 => write_cr(asm, 4, first),
        BuiltinFunction::MmioReadU8 => crate::mmio_runtime::read_u8(asm, first),
        BuiltinFunction::MmioReadU16 => crate::mmio_runtime::read_u16(asm, first),
        BuiltinFunction::MmioReadU32 => crate::mmio_runtime::read_u32(asm, first),
        BuiltinFunction::MmioReadU64 => crate::mmio_runtime::read_u64(asm, first),
        BuiltinFunction::MmioWriteU8 => crate::mmio_runtime::write_u8(asm, first, second),
        BuiltinFunction::MmioWriteU16 => crate::mmio_runtime::write_u16(asm, first, second),
        BuiltinFunction::MmioWriteU32 => crate::mmio_runtime::write_u32(asm, first, second),
        BuiltinFunction::MmioWriteU64 => crate::mmio_runtime::write_u64(asm, first, second),
        _ => return false,
    }
    true
}

pub fn cli(asm: &mut Assembler) {
    asm.cli();
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn sti(asm: &mut Assembler) {
    asm.sti();
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn hlt(asm: &mut Assembler) {
    asm.hlt();
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn iretq(asm: &mut Assembler) {
    asm.iretq();
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn inb(asm: &mut Assembler, port: Reg) {
    asm.mov_reg16(Reg::Rdx, port);
    asm.in_al_dx();
    asm.movzx8(Reg::Rax, Reg::Rax);
    asm.ret();
}

pub fn outb(asm: &mut Assembler, port: Reg, value: Reg) {
    asm.mov_reg8(Reg::Rax, value);
    asm.mov_reg16(Reg::Rdx, port);
    asm.out_dx_al();
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn lgdt(asm: &mut Assembler, address: Reg) {
    asm.lgdt_mem(address);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn lidt(asm: &mut Assembler, address: Reg) {
    asm.lidt_mem(address);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}

pub fn read_cr(asm: &mut Assembler, control: u8) {
    asm.read_cr(control, Reg::Rax);
    asm.ret();
}

pub fn write_cr(asm: &mut Assembler, control: u8, value: Reg) {
    asm.write_cr(control, value);
    asm.mov_imm64(Reg::Rax, 0);
    asm.ret();
}
