use crate::check_program;
use bpc_parser::parse_program;
use bpc_resolver::resolve_program;

fn error_codes(source: &str) -> Vec<String> {
    let program = match parse_program(source, "test.bplus") {
        Ok(program) => program,
        Err(error) => panic!("parse failed: {:?}", error.diagnostics()),
    };
    let resolution = match resolve_program(&program, "test.bplus") {
        Ok(resolution) => resolution,
        Err(error) => panic!("resolve failed: {:?}", error.diagnostics()),
    };
    match check_program(&program, &resolution, "test.bplus") {
        Ok(_) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    }
}

fn accepts(source: &str) {
    let codes = error_codes(source);
    assert!(codes.is_empty(), "unexpected diagnostics: {codes:?}");
}

fn rejects(source: &str, expected: &str) {
    let codes = error_codes(source);
    assert!(
        codes.iter().any(|code| code == expected),
        "expected {expected}, got {codes:?}"
    );
}

const VECTOR_PROGRAM: &str = "fn main() {\n\
    let a: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]\n\
    let b: [16]u8 = a\n\
    let va: u8x16 = a as u8x16\n\
    let vb: u8x16 = b as u8x16\n\
    let sum: u8x16 = va + vb\n\
    let diff: u8x16 = va - vb\n\
    let bits: u8x16 = (va & vb) | (va ^ vb)\n\
    let lanes: [16]u8 = sum as [16]u8\n\
    print_i64(lanes[0] as i64)\n\
    print_i64(sizeof(sum))\n\
    print_i64(sizeof(diff))\n\
    print_i64(sizeof(bits))\n\
}\n";

#[test]
fn accepts_vector_types_and_lane_operators() {
    accepts(VECTOR_PROGRAM);
    accepts(
        "fn main() { let a: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] let va: u8x16 = a as u8x16 let inv: u8x16 = ~va let same = va == ~inv let diff = va != inv print_bool(same) print_bool(diff) }",
    );
    accepts(
        "struct Holder { lanes: u16x8, count: i64 } fn mix(a: i32x4, b: i32x4) -> i32x4 { return (a + b) ^ (a & b) } fn main() { let a: [4]i32 = [1, 2, 3, 4] let b: [4]i32 = [5, 6, 7, 8] let v: i32x4 = mix(a as i32x4, b as i32x4); print_i64(sizeof(v)) }",
    );
}

#[test]
fn accepts_float_vector_arithmetic_and_comparisons() {
    accepts(
        "fn mix(a: f32x8, b: f32x8) -> f32x8 { return (a + b) * b - a / b } fn main() { let a: [8]f32 = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] let va: f32x8 = a as f32x8 let r: [8]f32 = mix(va, va) as [8]f32 let n: f32x8 = -va print_i64(r[0] as i64) print_bool(va == n) print_bool(va != n) }",
    );
    accepts(
        "fn scale(a: f64x4, b: f64x4) -> f64x4 { return a * b + a } fn main() { let a: [4]f64 = [1.0, 2.0, 3.0, 4.0] let v: f64x4 = scale(a as f64x4, a as f64x4) }",
    );
}

#[test]
fn rejects_unsupported_float_vector_operators() {
    rejects(
        "fn main() { let a: [8]f32 = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] let va: f32x8 = a as f32x8 let x = va & va print_i64(sizeof(x)) }",
        "E0302",
    );
    rejects(
        "fn main() { let a: [8]f32 = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] let va: f32x8 = a as f32x8 let x = ~va print_i64(sizeof(x)) }",
        "E0303",
    );
    rejects(
        "fn main() { let a: [8]f32 = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] let va: f32x8 = a as f32x8 let x = va < va print_bool(x) }",
        "E0302",
    );
    rejects(
        "fn main() { let a: [8]f32 = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] let b: [4]f64 = [1.0, 2.0, 3.0, 4.0] let c = (a as f32x8) + (b as f64x4) print_i64(sizeof(c)) }",
        "E0302",
    );
}

#[test]
fn rejects_unsupported_vector_operators() {
    rejects(
        "fn main() { let a: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] let va: u8x16 = a as u8x16 let x = va * va print_i64(sizeof(x)) }",
        "E0302",
    );
    rejects(
        "fn main() { let a: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] let va: u8x16 = a as u8x16 let x = va / va print_i64(sizeof(x)) }",
        "E0302",
    );
    rejects(
        "fn main() { let a: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] let va: u8x16 = a as u8x16 let x = va < va print_bool(x) }",
        "E0302",
    );
    rejects(
        "fn main() { let a: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] let va: u8x16 = a as u8x16 let x = va << 1 print_i64(sizeof(x)) }",
        "E0302",
    );
}

#[test]
fn rejects_vector_unary_and_bad_casts() {
    rejects(
        "fn main() { let a: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] let va: u8x16 = a as u8x16 let x = -va print_i64(sizeof(x)) }",
        "E0303",
    );
    rejects(
        "fn main() { let a: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] let va: u8x32 = a as u8x32 print_i64(sizeof(va)) }",
        "E0303",
    );
    rejects(
        "fn main() { let a: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] let va: u8x16 = a as u8x16 let vb: u16x8 = va let c = vb + va print_i64(sizeof(c)) }",
        "E0302",
    );
}

#[test]
fn accepts_bitplane_types_and_operators() {
    accepts(
        "fn mix(a: BitPlane<8>, b: BitPlane<8>) -> BitPlane<8> { return (a + b) ^ (a - b) & (a | b) } fn main() { let a: BitPlane<8> = 5 as BitPlane<8>; let b: BitPlane<8> = 3 as BitPlane<8>; let x = mix(a, b); let y = ~x; let same = x == y; print_bool(same); print_i64(sizeof(x)) }",
    );
    accepts(
        "fn mix(a: BitPlane<128>, b: BitPlane<128>) -> BitPlane<128> { return (a ^ b) | (a & ~b) } fn main() { let raw: [16]u8 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]; let a: BitPlane<128> = raw as BitPlane<128>; let b: BitPlane<128> = mix(a, ~a); let same = a == b; print_bool(same); let bytes: [16]u8 = b as [16]u8; print_i64(bytes[0] as i64) }",
    );
    accepts(
        "fn main() { let raw: [32]u8 = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32]; let p: BitPlane<256> = raw as BitPlane<256>; let q: BitPlane<256> = (p + p) ^ p; print_i64(sizeof(q)) }",
    );
}
