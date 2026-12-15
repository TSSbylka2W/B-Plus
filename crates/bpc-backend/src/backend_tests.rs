use crate::compile_elf;
use crate::compile_pe;
use crate::elf::{BASE, CODE_OFFSET};
use crate::pe::SECTION_RVA;
use crate::x64::{Assembler, Reg};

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
    let program = lower(source, "test.b+");
    match compile_elf(&program) {
        Ok(image) => image,
        Err(error) => panic!("backend failed: {error}"),
    }
}

fn compile_windows(source: &str) -> Vec<u8> {
    let program = lower(source, "test.b+");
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
    assert_eq!(relative, 10);
}

#[test]
fn emits_elf_header_for_hello() {
    let image = compile("fn main() { print(\"Hello, B+\") }");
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
fn emits_pe_header_for_hello() {
    let image = compile_windows("fn main() { print(\"Hello, B+\") }");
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
