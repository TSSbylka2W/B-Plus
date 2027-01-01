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

fn check_ok(source: &str) {
    let program = parse(source);
    let resolution = resolve(&program);
    if let Err(error) = check_program(&program, &resolution, "test.bplus") {
        panic!("check failed: {:?}", error.diagnostics());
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

fn structured(def: &str) -> String {
    format!("{def}\npipeline P {{ resource r {{ type = structured element = S }} }}\n")
}

#[test]
fn accepts_valid_gpu_struct() {
    let source = "#[repr(C)]\nstruct Item { id: u32, pos: [4]f32, flags: u64 }\npipeline P {\n\
        resource src { type = structured element = Item }\n\
        resource dst { type = rwstructured element = Item }\n\
        pass copy { read = src write = dst }\n}";
    check_ok(source);
    let source = "#[repr(C)]\nstruct Inner { a: f32, b: f32, c: f32, d: f32 }\n\
        #[repr(C)]\nstruct Outer { first: Inner, second: Inner }\n\
        pipeline P { resource r { type = structured element = Outer } }";
    check_ok(source);
}

#[test]
fn rejects_packed_and_big_endian_gpu_structs() {
    let codes = check_error_codes(&structured(
        "#[packed]\nstruct S { x: f32, y: f32, z: f32, w: f32 }",
    ));
    assert_eq!(codes, vec!["E0325".to_owned()]);
    let codes = check_error_codes(&structured(
        "#[repr(C)]\nstruct S { data: [4]be_u32, pad: [2]u64 }",
    ));
    assert_eq!(codes, vec!["E0326".to_owned()]);
}

#[test]
fn rejects_invalid_gpu_sizes_and_alignment() {
    let codes = check_error_codes(&structured("#[repr(C)]\nstruct S { x: f32 }"));
    assert_eq!(codes, vec!["E0327".to_owned()]);
    let codes = check_error_codes(&structured("#[repr(C)]\nstruct S { x: u64 }"));
    assert_eq!(codes, vec!["E0327".to_owned()]);
    let codes = check_error_codes(&structured("struct S { x: i64, y: i64 }"));
    assert_eq!(codes, vec!["E0327".to_owned()]);
    let codes = check_error_codes(&structured(
        "#[repr(C)]\nstruct S { #[align(16)] x: u32, y: u32, z: u32, w: u32 }",
    ));
    assert!(!codes.is_empty() && codes.iter().all(|code| code == "E0327"));
    let codes = check_error_codes(&structured(
        "#[repr(C)]\nstruct S { flag: bool, pad: [3]u64 }",
    ));
    assert_eq!(codes, vec!["E0327".to_owned()]);
}

#[test]
fn rejects_invalid_gpu_resource_declarations() {
    let missing = "pipeline P { resource r { type = structured element = S } }";
    assert!(check_error_codes(missing).contains(&"E0327".to_owned()));
    let not_structured = "#[repr(C)]\nstruct S { x: f32, y: f32, z: f32, w: f32 }\npipeline P { resource r { type = input element = S } }";
    assert!(check_error_codes(not_structured).contains(&"E0327".to_owned()));
    let nested = "#[packed]\nstruct P { x: u32 }\n#[repr(C)]\nstruct S { p: P, a: u32, b: u64 }\npipeline P2 { resource r { type = structured element = S } }";
    assert!(check_error_codes(nested).contains(&"E0325".to_owned()));
}

#[test]
fn gpu_layout_attribute_validates_struct_definition() {
    check_ok("#[gpu_layout]\n#[repr(C)]\nstruct Item { id: u32, pos: [4]f32, flags: u64 }");
    let codes = check_error_codes("#[gpu_layout]\n#[repr(C)]\nstruct S { x: f32 }");
    assert_eq!(codes, vec!["E0327".to_owned()]);
    let codes = check_error_codes("#[gpu_layout]\nstruct S { x: f32, y: f32, z: f32, w: f32 }");
    assert_eq!(codes, vec!["E0327".to_owned()]);
    let codes = check_error_codes(
        "#[gpu_layout(1)]\n#[repr(C)]\nstruct S { x: f32, y: f32, z: f32, w: f32 }",
    );
    assert!(codes.contains(&"E0320".to_owned()));
    let codes = check_error_codes("#[gpu_layout]\n#[repr(C)]\nstruct S { x: be_u32, y: [2]u64 }");
    assert_eq!(codes, vec!["E0326".to_owned()]);
}
