use crate::check_program;
use bpc_parser::ast::Program;
use bpc_parser::parse_program;
use bpc_resolver::{Resolution, resolve_program};

fn parse(source: &str) -> Program {
    match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    }
}

fn resolve(program: &Program) -> Resolution {
    match resolve_program(program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    }
}

fn check_error_codes(source: &str) -> Vec<String> {
    let program = parse(source);
    let resolution = resolve(&program);
    match check_program(&program, &resolution, "test.bplus") {
        Ok(_) => panic!("expected type checking to fail"),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    }
}

fn check_ok(source: &str) {
    let program = parse(source);
    let resolution = resolve(&program);
    assert!(check_program(&program, &resolution, "test.bplus").is_ok());
}

fn layout_of(source: &str, name: &str) -> crate::StructLayout {
    let program = parse(source);
    let resolution = resolve(&program);
    let checked = match check_program(&program, &resolution, "test.bplus") {
        Ok(checked) => checked,
        Err(error) => panic!("check failed: {:?}", error.diagnostics()),
    };
    let def = resolution.lookup_from_root(name).expect("def");
    checked
        .layouts()
        .struct_layout(def)
        .cloned()
        .expect("layout")
}

#[test]
fn computes_repr_c_layout_with_alignment() {
    let source = "#[repr(C)]\n#[align(16)]\nstruct Packet {\n #[align(4)]\n tag: u16,\n magic: be_u32,\n len: u32,\n payload: [16]u8,\n}\nfn main() {}\n";
    let layout = layout_of(source, "Packet");
    assert!(layout.repr_c);
    assert!(!layout.packed);
    assert_eq!(layout.size, 32);
    assert_eq!(layout.align, 16);
    let offsets: Vec<u64> = layout.fields.iter().map(|field| field.offset).collect();
    assert_eq!(offsets, vec![0, 4, 8, 12]);
    let sizes: Vec<u64> = layout.fields.iter().map(|field| field.size).collect();
    assert_eq!(sizes, vec![2, 4, 4, 16]);
    assert_eq!(layout.fields[0].align, 4);
    assert_eq!(layout.fields[1].ty, crate::Ty::Int(crate::IntKind::BeU32));
}

#[test]
fn computes_packed_layout_with_unaligned_fields() {
    let source =
        "#[packed]\nstruct Dense {\n flag: u8,\n tag: u16,\n magic: be_u32,\n}\nfn main() {}\n";
    let layout = layout_of(source, "Dense");
    assert!(layout.packed);
    assert_eq!(layout.size, 7);
    assert_eq!(layout.align, 1);
    let offsets: Vec<u64> = layout.fields.iter().map(|field| field.offset).collect();
    assert_eq!(offsets, vec![0, 1, 3]);
    assert!(!layout.fields[0].unaligned);
    assert!(layout.fields[1].unaligned);
    assert!(layout.fields[2].unaligned);
}

#[test]
fn lays_out_plain_structs_with_natural_field_types() {
    let pair = layout_of("struct Pair { a: i64, b: i64 }\nfn main() {}\n", "Pair");
    assert_eq!(pair.size, 16);
    assert_eq!(pair.align, 8);
    assert_eq!(pair.fields[0].offset, 0);
    assert_eq!(pair.fields[1].offset, 8);
    let mixed = layout_of(
        "struct Mixed { flag: bool, tag: u16, value: i32, score: f64, byte: u8 }\nfn main() {}\n",
        "Mixed",
    );
    assert_eq!(mixed.size, 16);
    assert_eq!(mixed.align, 8);
    let offsets: Vec<u64> = mixed.fields.iter().map(|field| field.offset).collect();
    assert_eq!(offsets, vec![14, 12, 8, 0, 15]);
    let sizes: Vec<u64> = mixed.fields.iter().map(|field| field.size).collect();
    assert_eq!(sizes, vec![1, 2, 4, 8, 1]);
    let dense = layout_of("struct Dense { a: u8, b: u8 }\nfn main() {}\n", "Dense");
    assert_eq!(dense.size, 2);
    assert_eq!(dense.align, 1);
    let nested = layout_of(
        "struct Inner { a: i32, b: i16 }\nstruct Outer { tag: u8, inner: Inner, items: [3]u16 }\nfn main() {}\n",
        "Outer",
    );
    assert_eq!(nested.size, 16);
    assert_eq!(nested.align, 4);
    let offsets: Vec<u64> = nested.fields.iter().map(|field| field.offset).collect();
    assert_eq!(offsets, vec![14, 0, 8]);
    let packed_plain = layout_of(
        "struct BadOrder { a: u8, b: i64, c: u8, d: i32 }\nfn main() {}\n",
        "BadOrder",
    );
    assert_eq!(packed_plain.size, 16);
    let offsets: Vec<u64> = packed_plain
        .fields
        .iter()
        .map(|field| field.offset)
        .collect();
    assert_eq!(offsets, vec![12, 0, 13, 8]);
    let c_order = layout_of(
        "#[repr(C)]\nstruct COrder { a: u8, b: i64, c: u8, d: i32 }\nfn main() {}\n",
        "COrder",
    );
    assert_eq!(c_order.size, 24);
    check_ok("struct UsesRef { next: &mut i64, values: [4]i32 }\nfn main() {}\n");
}

#[test]
fn reports_layout_attribute_errors() {
    assert_eq!(
        check_error_codes("#[bogus]\nstruct S { x: i64 }\nfn main() {}"),
        vec!["E0320".to_owned()]
    );
    assert_eq!(
        check_error_codes("#[packed]\n#[packed]\nstruct S { x: u8 }\nfn main() {}"),
        vec!["E0320".to_owned()]
    );
    assert_eq!(
        check_error_codes("#[repr(Rust)]\nstruct S { x: i64 }\nfn main() {}"),
        vec!["E0320".to_owned()]
    );
    assert_eq!(
        check_error_codes("#[repr(C)]\n#[align(3)]\nstruct S { x: u64 }\nfn main() {}"),
        vec!["E0321".to_owned()]
    );
    assert_eq!(
        check_error_codes("#[repr(C)]\n#[align(2)]\nstruct S { x: u64 }\nfn main() {}"),
        vec!["E0321".to_owned()]
    );
    assert_eq!(
        check_error_codes("#[repr(C)]\nstruct S { #[align(2)] x: u32 }\nfn main() {}"),
        vec!["E0321".to_owned()]
    );
    assert_eq!(
        check_error_codes("#[packed]\n#[align(16)]\nstruct S { x: u8 }\nfn main() {}"),
        vec!["E0321".to_owned()]
    );
    assert_eq!(
        check_error_codes("#[packed]\nstruct S { #[align(4)] x: u8 }\nfn main() {}"),
        vec!["E0321".to_owned()]
    );
}

#[test]
fn reports_layout_overflow_and_recursion() {
    let codes = check_error_codes(
        "#[repr(C)]\nstruct Huge { data: [18446744073709551615]u8 }\nfn main() {}",
    );
    assert!(codes.iter().any(|code| code == "E0322"));
    let codes = check_error_codes(
        "#[repr(C)]\nstruct A { b: B }\n#[repr(C)]\nstruct B { a: A }\nfn main() {}",
    );
    assert!(codes.iter().any(|code| code == "E0322"));
}

#[test]
fn lays_out_big_endian_types_and_checks_conversions() {
    let source = "#[repr(C)]\nstruct Fields { a: be_u16, b: be_u32, c: be_u64 }\nfn main() {}\n";
    let layout = layout_of(source, "Fields");
    let offsets: Vec<u64> = layout.fields.iter().map(|field| field.offset).collect();
    assert_eq!(offsets, vec![0, 4, 8]);
    let sizes: Vec<u64> = layout.fields.iter().map(|field| field.size).collect();
    assert_eq!(sizes, vec![2, 4, 8]);
    assert_eq!(layout.size, 16);
    assert_eq!(layout.align, 8);
    assert_eq!(
        check_error_codes("fn f(x: be_u32) -> u32 { return x }\nfn main() {}"),
        vec!["E0324".to_owned()]
    );
    assert_eq!(
        check_error_codes("fn f(x: u32) -> be_u32 { return x }\nfn main() {}"),
        vec!["E0324".to_owned()]
    );
    check_ok("fn f(x: be_u32) -> u32 { return x as u32 }\nfn main() {}");
}

#[test]
fn lays_out_field_views_with_explicit_offsets_and_bounds() {
    let source = "field Header : Bytes<16> { tag: u16 @ 0, flags: u8 @ 3, value: u32 @ 4, big: be_u64 @ 8 }\nfn main() {}\n";
    let layout = layout_of(source, "Header");
    assert_eq!(layout.size, 16);
    assert_eq!(layout.align, 1);
    let offsets: Vec<u64> = layout.fields.iter().map(|field| field.offset).collect();
    assert_eq!(offsets, vec![0, 3, 4, 8]);
    let sizes: Vec<u64> = layout.fields.iter().map(|field| field.size).collect();
    assert_eq!(sizes, vec![2, 1, 4, 8]);
    assert!(!layout.fields[1].unaligned);
    assert_eq!(
        check_error_codes("field Bad : Bytes<8> { wide: u64 @ 4 }\nfn main() {}"),
        vec!["E0323".to_owned()]
    );
    assert_eq!(
        check_error_codes("field Bad : Bytes<8> { tail: u16 @ 7 }\nfn main() {}"),
        vec!["E0323".to_owned()]
    );
    assert_eq!(
        check_error_codes("field Empty : Bytes<0> {}\nfn main() {}"),
        vec!["E0323".to_owned()]
    );
}

#[test]
fn aligns_type_qualified_field() {
    let source = "struct Row {\n a: u8\n b: Aligned<32, i64>\n c: u8\n}\nfn main() {}\n";
    let layout = layout_of(source, "Row");
    assert_eq!(layout.align, 32);
    assert_eq!(layout.fields[1].offset, 32);
    assert_eq!(layout.fields[1].align, 32);
    assert_eq!(layout.size, 64);
}
