use crate::x64::{Assembler, Mem, Reg};

#[test]
fn assembler_encodes_bswap_rol_and_byte_loads() {
    let mut asm = Assembler::new();
    asm.bswap32(Reg::Rax);
    asm.bswap64(Reg::Rax);
    asm.bswap32(Reg::R8);
    asm.bswap64(Reg::R8);
    asm.rol16_8(Reg::Rax);
    asm.rol16_8(Reg::R8);
    let code = asm.finish();
    assert_eq!(
        code.bytes,
        vec![
            0x0F, 0xC8, 0x48, 0x0F, 0xC8, 0x41, 0x0F, 0xC8, 0x49, 0x0F, 0xC8, 0x66, 0xC1, 0xC0,
            0x08, 0x66, 0x41, 0xC1, 0xC0, 0x08,
        ]
    );
}

#[test]
fn assembler_encodes_typed_memory_access() {
    let mut asm = Assembler::new();
    asm.mov32_mem(Reg::Rax, Mem::new(Reg::Rax, 0));
    asm.mov_mem_reg32(Mem::new(Reg::R10, 0), Reg::Rax);
    asm.movsx8_mem(Reg::Rax, Mem::new(Reg::Rax, 0));
    asm.movzx16_mem(Reg::Rax, Mem::new(Reg::Rax, 0));
    let code = asm.finish();
    assert_eq!(
        code.bytes,
        vec![
            0x8B, 0x80, 0, 0, 0, 0, 0x41, 0x89, 0x82, 0, 0, 0, 0, 0x48, 0x0F, 0xBE, 0x80, 0, 0, 0,
            0, 0x48, 0x0F, 0xB7, 0x80, 0, 0, 0, 0,
        ]
    );
}

#[test]
fn assembler_encodes_scaled_index_memory() {
    let mut asm = Assembler::new();
    asm.mov_reg_mem(Reg::Rax, Mem::with_scaled_index(Reg::R10, Reg::R11, 8, 8));
    let code = asm.finish();
    assert_eq!(code.bytes, vec![0x4B, 0x8B, 0x84, 0xDA, 8, 0, 0, 0]);
}
