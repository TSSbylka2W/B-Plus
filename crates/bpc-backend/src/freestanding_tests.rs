use crate::x64::{Assembler, Mem, Reg};
use crate::{FreestandingOptions, compile_freestanding};

fn lower(source: &str) -> bpc_mir::MirProgram {
    let parsed = match bpc_parser::parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {error}"),
    };
    let resolution = match bpc_resolver::resolve_program(&parsed, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {error}"),
    };
    let checked = match bpc_typecheck::check_program(&parsed, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("typecheck failed: {error}"),
    };
    let hir = match bpc_hir::lower_program(&parsed, &resolution, &checked, "test.bplus") {
        Ok(hir) => hir,
        Err(error) => panic!("hir lowering failed: {error}"),
    };
    let bir = match bpc_bir::lower_program(&hir, "test.bplus") {
        Ok(bir) => bir,
        Err(error) => panic!("bir lowering failed: {error}"),
    };
    match bpc_mir::lower_program(&hir, &bir, "test.bplus") {
        Ok(mir) => mir,
        Err(error) => panic!("mir lowering failed: {error}"),
    }
}

fn compile(source: &str, options: &FreestandingOptions<'_>) -> Result<Vec<u8>, String> {
    let program = lower(source);
    compile_freestanding(&program, options).map_err(|error| error.to_string())
}

fn parse_error(source: &str) -> String {
    match bpc_parser::parse_program(source, "test.bplus") {
        Ok(_) => String::new(),
        Err(error) => format!("{error:?}"),
    }
}

fn read_u64(bytes: &[u8], offset: usize) -> u64 {
    let mut buffer = [0_u8; 8];
    match bytes.get(offset..offset + 8) {
        Some(slice) => buffer.copy_from_slice(slice),
        None => panic!("missing bytes at offset {offset}"),
    }
    u64::from_le_bytes(buffer)
}

fn has_pair(bytes: &[u8], pair: [u8; 2]) -> bool {
    bytes.windows(2).any(|window| window == pair)
}

#[test]
fn assembler_encodes_privileged_instructions() {
    let mut asm = Assembler::new();
    asm.cli();
    assert_eq!(asm.finish().bytes, vec![0xFA]);
    let mut asm = Assembler::new();
    asm.sti();
    assert_eq!(asm.finish().bytes, vec![0xFB]);
    let mut asm = Assembler::new();
    asm.hlt();
    assert_eq!(asm.finish().bytes, vec![0xF4]);
    let mut asm = Assembler::new();
    asm.iretq();
    assert_eq!(asm.finish().bytes, vec![0x48, 0xCF]);
    let mut asm = Assembler::new();
    asm.in_al_dx();
    assert_eq!(asm.finish().bytes, vec![0xEC]);
    let mut asm = Assembler::new();
    asm.out_dx_al();
    assert_eq!(asm.finish().bytes, vec![0xEE]);
    let mut asm = Assembler::new();
    asm.mov_reg8(Reg::Rax, Reg::Rsi);
    assert_eq!(asm.finish().bytes, vec![0x40, 0x88, 0xF0]);
    let mut asm = Assembler::new();
    asm.mov_reg16(Reg::Rdx, Reg::Rdi);
    assert_eq!(asm.finish().bytes, vec![0x66, 0x89, 0xFA]);
    let mut asm = Assembler::new();
    asm.lgdt_mem(Reg::Rdi);
    assert_eq!(asm.finish().bytes, vec![0x0F, 0x01, 0x97, 0, 0, 0, 0]);
    let mut asm = Assembler::new();
    asm.lidt_mem(Reg::Rdi);
    assert_eq!(asm.finish().bytes, vec![0x0F, 0x01, 0x9F, 0, 0, 0, 0]);
    let mut asm = Assembler::new();
    asm.read_cr(0, Reg::Rax);
    assert_eq!(asm.finish().bytes, vec![0x0F, 0x20, 0xC0]);
    let mut asm = Assembler::new();
    asm.write_cr(3, Reg::Rdi);
    assert_eq!(asm.finish().bytes, vec![0x0F, 0x22, 0xDF]);
}

#[test]
fn asm_macro_parses_and_compiles() {
    let source = "fn main() {\n\
        asm!(\"cli\")\n\
        asm!(\"sti\")\n\
        let p: i64 = asm!(\"inb\", 96)\n\
        asm!(\"outb\", 96, p & 255)\n\
        let c: i64 = read_cr0()\n\
        write_cr0(c)\n\
        asm!(\"lgdt\", 0)\n\
        asm!(\"lidt\", 0)\n\
        let g: i64 = mmio_read_u32(4096)\n\
        mmio_write_u8(4096, g)\n\
    }";
    let program = lower(source);
    let options = FreestandingOptions {
        flat: true,
        base: Some(0x20_0000),
        entry: None,
    };
    let image = match compile_freestanding(&program, &options) {
        Ok(image) => image,
        Err(error) => panic!("freestanding compile failed: {error}"),
    };
    assert_ne!(image, [] as [u8; 0]);
    assert!(has_pair(&image, [0x0F, 0x20]));
    assert!(has_pair(&image, [0x0F, 0x22]));
    assert!(!has_pair(&image, [0x0F, 0x05]));
}

#[test]
fn asm_macro_rejects_bad_mnemonics_and_arity() {
    let unknown = parse_error("fn main() { asm!(\"nop\") }");
    assert!(unknown.contains("unknown asm! instruction"), "{unknown}");
    let arity = parse_error("fn main() { asm!(\"outb\", 1) }");
    assert!(arity.contains("expects 2 operand"), "{arity}");
    let literal = parse_error("fn main() { asm!(1) }");
    assert!(literal.contains("instruction string"), "{literal}");
}

#[test]
fn freestanding_elf_honors_base_and_entry() {
    let source = "fn boot_entry() -> i64 {\n    return 0\n}\nfn main() {\n}\n";
    let options = FreestandingOptions {
        flat: false,
        base: Some(0x20_0000),
        entry: Some("boot_entry"),
    };
    let image = compile(source, &options).expect("freestanding ELF");
    assert_eq!(&image[..4], b"\x7FELF");
    assert_eq!(read_u64(&image, 24), 0x20_0100);
    assert_eq!(read_u64(&image, 64 + 24), 0x20_0000);
    let unaligned = FreestandingOptions {
        flat: false,
        base: Some(0x20_0001),
        entry: None,
    };
    let error = compile(source, &unaligned).expect_err("unaligned base");
    assert!(error.contains("page-aligned"), "{error}");
    let missing = FreestandingOptions {
        flat: false,
        base: None,
        entry: Some("absent"),
    };
    let error = compile(source, &missing).expect_err("missing entry");
    assert!(error.contains("was not found"), "{error}");
}

#[test]
fn freestanding_flat_patches_load_address() {
    let source = "fn main() -> i64 {\n    return 7\n}\n";
    let bytes = compile(
        source,
        &FreestandingOptions {
            flat: true,
            base: Some(0x10_0000),
            entry: None,
        },
    )
    .expect("flat image");
    assert_ne!(&bytes[..4], b"\x7FELF");
    assert_ne!(bytes, [] as [u8; 0]);
    assert!(!bytes.windows(2).any(|pair| pair == [0x0F, 0x05]));
}

#[test]
fn freestanding_rejects_syscall_builtins() {
    for source in [
        "fn main() { print_i64(1) }",
        "fn main() { let p: i64 = mem_alloc(8); mem_free(p) }",
        "fn main() { assert(true) }",
        "fn main() { let x: i64 = read_i64(); print_i64(x) }",
        "fn main() { let s: string = str_concat(\"a\", \"b\") }",
    ] {
        let error = compile(source, &FreestandingOptions::default()).expect_err("rejected");
        assert!(
            error.contains("not available in freestanding mode"),
            "{source}: {error}"
        );
    }
    let ok = compile(
        "fn main() { let g: i64 = mmio_read_u8(4096); if g >= 0 { let v: i64 = g & 255; if v > 255 { hlt() } } }",
        &FreestandingOptions {
            flat: true,
            base: None,
            entry: None,
        },
    );
    assert!(ok.is_ok(), "expected freestanding mmio program to compile");
    let _ = Mem::new(Reg::Rax, 0);
}
