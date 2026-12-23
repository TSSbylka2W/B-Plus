use crate::elf::{BASE, CODE_OFFSET};
use crate::pe::SECTION_RVA;
use crate::x64::{Assembler, Mem, Reg};
use crate::{compile_dll, compile_elf, compile_pe};

fn lower(source: &str, file: &str) -> bpc_mir::MirProgram {
    let parsed = match bpc_parser::parse_program(source, file) {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {error}"),
    };
    let resolution = match bpc_resolver::resolve_program(&parsed, file) {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {error}"),
    };
    let checked = match bpc_typecheck::check_program(&parsed, &resolution, file) {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {error}"),
    };
    let hir = match bpc_hir::lower_program(&parsed, &resolution, &checked, file) {
        Ok(hir) => hir,
        Err(error) => panic!("hir lowering failed: {error}"),
    };
    let bir = match bpc_bir::lower_program(&hir, file) {
        Ok(bir) => bir,
        Err(error) => panic!("bir lowering failed: {error}"),
    };
    match bpc_mir::lower_program(&hir, &bir, file) {
        Ok(mir) => mir,
        Err(error) => panic!("mir lowering failed: {error}"),
    }
}

fn compile(source: &str) -> Vec<u8> {
    let program = lower(source, "test.bplus");
    match compile_elf(&program) {
        Ok(image) => image,
        Err(error) => panic!("backend failed: {error}"),
    }
}

fn compile_windows(source: &str) -> Vec<u8> {
    let program = lower(source, "test.bplus");
    match compile_pe(&program) {
        Ok(image) => image,
        Err(error) => panic!("backend failed: {error}"),
    }
}

fn read<const N: usize>(bytes: &[u8], offset: usize) -> [u8; N] {
    bytes
        .get(offset..offset.saturating_add(N))
        .and_then(|slice| <[u8; N]>::try_from(slice).ok())
        .unwrap_or_else(|| panic!("missing bytes at offset {offset}"))
}

#[test]
fn assembler_encodes_mov_imm64() {
    let mut asm = Assembler::new();
    asm.mov_imm64(Reg::Rax, 0x1122_3344_5566_7788);
    let code = asm.finish();
    assert_eq!(&code.bytes[..2], &[0x48, 0xB8]);
    assert_eq!(&code.bytes[2..], &0x1122_3344_5566_7788_u64.to_le_bytes());
}

#[test]
fn assembler_encodes_bsf() {
    let mut asm = Assembler::new();
    asm.bsf(Reg::R9, Reg::R10);
    let code = asm.finish();
    assert_eq!(code.bytes, vec![0x4D, 0x0F, 0xBC, 0xCA]);
}

#[test]
fn assembler_encodes_bsf_with_mixed_low_high_registers() {
    let mut asm = Assembler::new();
    asm.bsf(Reg::Rax, Reg::R10);
    asm.bsf(Reg::R10, Reg::Rax);
    asm.bsf32(Reg::Rdx, Reg::R11);
    asm.bsf32(Reg::R11, Reg::Rdx);
    let code = asm.finish();
    assert_eq!(
        code.bytes,
        vec![
            0x49, 0x0F, 0xBC, 0xC2, 0x4C, 0x0F, 0xBC, 0xD0, 0x41, 0x0F, 0xBC, 0xD3, 0x44, 0x0F,
            0xBC, 0xDA
        ]
    );
}

#[test]
fn assembler_patches_relative_jump() {
    let mut asm = Assembler::new();
    let target = asm.label();
    asm.jump(target);
    asm.mov_imm64(Reg::Rax, 1);
    asm.bind(target);
    asm.ret();
    let code = asm.finish();
    assert_eq!(code.bytes.first().copied(), Some(0xE9));
    let relative = i32::from_le_bytes(read::<4>(&code.bytes, 1));
    assert_eq!(relative, 5);
}

#[test]
fn emits_elf_header_for_hello() {
    let image = compile("fn main() { print(\"Hello, B-Plus\") }");
    assert_eq!(&image[..4], b"\x7FELF");
    assert_eq!(image.get(4).copied(), Some(2));
    assert_eq!(image.get(5).copied(), Some(1));
    let machine = u16::from_le_bytes(read::<2>(&image, 18));
    assert_eq!(machine, 62);
    let entry = u64::from_le_bytes(read::<8>(&image, 24));
    let offset = entry.saturating_sub(BASE);
    assert!(offset >= u64::try_from(CODE_OFFSET).unwrap_or(0));
    assert!(offset < u64::try_from(image.len()).unwrap_or(0));
}

#[test]
fn compile_elf_supports_arithmetic_and_calls() {
    let source = "fn add(a: i64, b: i64) -> i64 { return a + b; }\n\
                  fn main() { print_i64(add(19, 23)); }";
    let image = compile(source);
    assert_eq!(&image[..4], b"\x7FELF");
    assert!(image.len() > CODE_OFFSET);
}

#[test]
fn compile_stack_arguments_for_both_targets() {
    let source = "fn sum10(a: i64, b: i64, c: i64, d: i64, e: i64, f: i64, g: i64, h: i64, i: i64, j: i64) -> i64 { return a + b * 2 + c * 3 + d * 4 + e * 5 + f * 6 + g * 7 + h * 8 + i * 9 + j * 10 } fn main() { print_i64(sum10(1, 2, 3, 4, 5, 6, 7, 8, 9, 10)) }";
    let elf = compile(source);
    assert_eq!(&elf[..4], b"\x7FELF");
    let pe = compile_windows(source);
    assert_eq!(&pe[..2], b"MZ");
}

#[test]
fn emits_pe_header_for_hello() {
    let image = compile_windows("fn main() { print(\"Hello, B-Plus\") }");
    assert_eq!(&image[..2], b"MZ");
    assert_eq!(u32::from_le_bytes(read::<4>(&image, 0x3C)), 0x40);
    assert_eq!(&image[0x40..0x44], b"PE\0\0");
    assert_eq!(u16::from_le_bytes(read::<2>(&image, 0x44)), 0x8664);
    assert_eq!(u16::from_le_bytes(read::<2>(&image, 0x54)), 240);
    assert_eq!(u16::from_le_bytes(read::<2>(&image, 0x58)), 0x20B);
    assert_eq!(u16::from_le_bytes(read::<2>(&image, 0x9C)), 3);
    let entry = u32::from_le_bytes(read::<4>(&image, 0x68));
    assert!(entry >= SECTION_RVA);
    let import = u32::from_le_bytes(read::<4>(&image, 0xD0));
    let iat = u32::from_le_bytes(read::<4>(&image, 0x128));
    assert!(import >= SECTION_RVA);
    assert!(iat >= SECTION_RVA);
}

#[test]
fn compile_pe_supports_arithmetic_and_calls() {
    let source = "fn add(a: i64, b: i64) -> i64 { return a + b; }\n\
                  fn main() { print_i64(add(19, 23)); }";
    let image = compile_windows(source);
    assert_eq!(&image[..2], b"MZ");
    assert!(image.len() > 0x200);
}

#[test]
fn compile_file_io_builtins_for_both_targets() {
    let source = "fn main() { let p: string = \"x.tmp\" let ok: bool = file_exists(p) let n: i64 = file_size(p) let w: i64 = write_file(p, \"abc\") let a: i64 = append_file(p, \"def\") let t: string = read_file(p) let fd: i64 = file_open(p, 0) var buf: [3]u8 let r: i64 = file_read(fd, &mut buf[0], 3) let c: i64 = file_close(fd) let d: i64 = file_remove(p) print_bool(ok) print_i64(n + w + a + strlen(t) + r + c + d) }";
    let elf = compile(source);
    assert_eq!(&elf[..4], b"\x7fELF");
    let pe = compile_windows(source);
    assert_eq!(&pe[..2], b"MZ");
}

#[test]
fn compile_memory_and_string_builtins_for_both_targets() {
    let source = "fn main() {\n\
        let p: i64 = mem_alloc(32)\n\
        let s: i64 = mem_set(p, 65, 8)\n\
        let c: i64 = mem_copy(p, p, 8)\n\
        let a: i64 = mem_read_u8(p, 0)\n\
        let b: i64 = mem_write_u8(p, 1, 66)\n\
        let d: i64 = mem_write_i64(p, 8, 7)\n\
        let e: i64 = mem_read_i64(p, 8)\n\
        let f: i64 = mem_free(p)\n\
        let q: i64 = mem_alloc(8)\n\
        let g: i64 = mem_free_secret(q, 8)\n\
        let joined: string = str_concat(\"ab\", \"cd\")\n\
        let text: string = i64_to_string(-42)\n\
        print_bool(joined == \"\")\n\
        print(text)\n\
        print_i64(a + b + c + d + e + f + g + s + strlen(joined))\n\
    }";
    let elf = compile(source);
    assert_eq!(&elf[..4], b"\x7fELF");
    let pe = compile_windows(source);
    assert_eq!(&pe[..2], b"MZ");
}

#[test]
fn compile_sizeof_and_alignof_for_both_targets() {
    let source = "struct Pair { a: i64, b: i32 } fn main() { let x: i64 = sizeof(Pair) + alignof([4]u16) + sizeof(1) print_i64(x) }";
    let elf = compile(source);
    assert_eq!(&elf[..4], b"\x7fELF");
    let pe = compile_windows(source);
    assert_eq!(&pe[..2], b"MZ");
}

#[test]
fn compile_read_i64_for_both_targets() {
    let source = "fn main() { let x: i64 = read_i64() print_i64(x + 1) }";
    let elf = compile(source);
    assert_eq!(&elf[..4], b"\x7fELF");
    let pe = compile_windows(source);
    assert_eq!(&pe[..2], b"MZ");
}

#[test]
fn compile_raw_pointers_for_both_targets() {
    let source = "fn store(p: *i64, v: i64) {\n *p = v\n}\nfn main() {\n var x: i64 = 1\n let p: *i64 = (&mut x) as *i64\n store(p, 5)\n let q: *i64 = null\n print_bool(q == null)\n print_i64(x + sizeof(p))\n}\n";
    let elf = compile(source);
    assert_eq!(&elf[..4], b"\x7fELF");
    let pe = compile_windows(source);
    assert_eq!(&pe[..2], b"MZ");
}

#[test]
fn dll_image_has_sorted_exports() {
    let source = "export fn add(a: i64, b: i64) -> i64 { return a + b }\n\
                  export fn zeta() -> i64 { return 9 }\nfn main() {}";
    let program = lower(source, "test.bplus");
    let names = vec!["zeta".to_owned(), "add".to_owned()];
    let image = match compile_dll(&program, &names, "test.dll") {
        Ok(image) => image,
        Err(error) => panic!("dll failed: {error}"),
    };
    assert_eq!(&image[..2], b"MZ");
    assert_eq!(u16::from_le_bytes(read::<2>(&image, 0x56)) & 0x2000, 0x2000);
    let export_rva = u32::from_le_bytes(read::<4>(&image, 0xC8));
    assert!(export_rva >= SECTION_RVA);
    let offset = |rva: u32| -> usize {
        usize::try_from(rva.saturating_sub(SECTION_RVA))
            .unwrap_or(0)
            .saturating_add(0x200)
    };
    let dir = offset(export_rva);
    assert_eq!(
        u32::from_le_bytes(read::<4>(&image, dir.saturating_add(24))),
        2
    );
    let names_rva = u32::from_le_bytes(read::<4>(&image, dir.saturating_add(32)));
    let first = u32::from_le_bytes(read::<4>(&image, offset(names_rva)));
    let second = u32::from_le_bytes(read::<4>(&image, offset(names_rva).saturating_add(4)));
    assert_eq!(
        &image[offset(first)..offset(first).saturating_add(4)],
        b"add\0"
    );
    assert_eq!(
        &image[offset(second)..offset(second).saturating_add(5)],
        b"zeta\0"
    );
    assert!(compile_dll(&program, &["missing".to_owned()], "test.dll").is_err());
}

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
