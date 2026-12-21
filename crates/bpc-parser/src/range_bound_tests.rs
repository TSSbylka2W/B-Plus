use crate::ast::{ItemKind, RangeBound, TypeExpr};
use crate::{load_program, parse_program};

fn parser_codes(source: &str) -> Vec<String> {
    match parse_program(source, "test.bplus") {
        Ok(_) => Vec::new(),
        Err(error) => error
            .diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.id().to_owned())
            .collect(),
    }
}

#[test]
fn parser_accepts_symbolic_range_bounds() {
    let source = "struct Buf<const N: i64> { data: [N]i64 }\n\
        fn get<const N: i64>(buf: Buf<N>, idx: i64[0..N]) -> i64 { return buf.data[idx] }\n\
        fn main() { }\n";
    assert_eq!(parser_codes(source).len(), 0);
    let ty = TypeExpr::parse_text("i64[-N..M]").expect("parse symbolic range");
    let TypeExpr::Range { lo, hi, .. } = ty else {
        panic!("expected range type");
    };
    assert_eq!(
        lo,
        RangeBound::Param {
            negative: true,
            name: "N".to_owned()
        }
    );
    assert_eq!(
        hi,
        RangeBound::Param {
            negative: false,
            name: "M".to_owned()
        }
    );
}

#[test]
fn parser_rejects_bad_symbolic_range_base_and_bounds() {
    for annotation in [
        "bool[0..N]",
        "i64[0..99999999999999999999999]",
        "i64[N..]",
        "i64[..N]",
    ] {
        let source = format!("fn f(x: {annotation}) {{ }} fn main() {{ }}");
        let found = parser_codes(&source);
        assert!(
            found.iter().any(|code| code == "E0444"),
            "expected E0444 for `{annotation}`, got {found:?}"
        );
    }
}

#[test]
fn monomorphization_substitutes_symbolic_range_bounds() {
    let source = "struct Buf<const N: i64> { data: [N]i64 }\n\
        fn get<const N: i64>(buf: Buf<N>, idx: i64[0..N]) -> i64 { return buf.data[idx] }\n\
        fn main() {\n\
            let b: Buf<4> = Buf::<4> { data: [10, 20, 30, 40] };\n\
            print_i64(get::<4>(b, 2));\n\
        }\n";
    let program = load_program(source, "test.bplus").expect("load program");
    let mut found = false;
    for item in program.items() {
        let ItemKind::Function(function) = &item.kind else {
            continue;
        };
        if function.name != "get__4" {
            continue;
        }
        assert_eq!(function.params[1].ty.render(), "i64[0..4]");
        assert_eq!(function.params[0].ty.render(), "Buf__4");
        found = true;
    }
    assert!(found, "expected monomorphized get__4");
}

#[test]
fn unknown_and_invalid_symbolic_range_bounds_are_rejected() {
    let unknown = "fn get<const N: i64>(idx: i64[0..M]) -> i64 { return idx }\n\
        fn main() { print_i64(get::<4>(0)) }\n";
    let Err(diagnostics) = load_program(unknown, "test.bplus") else {
        panic!("expected unknown const parameter failure");
    };
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id() == "E0001"
                && diagnostic.message().contains("unknown const parameter `M`")),
        "diagnostics: {diagnostics:?}"
    );
    let invalid = "fn get<const N: i64>(idx: i64[0..N]) -> i64 { return idx }\n\
        fn main() { print_i64(get::<0>(0)) }\n";
    let Err(diagnostics) = load_program(invalid, "test.bplus") else {
        panic!("expected invalid resolved range failure");
    };
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id() == "E0444"),
        "diagnostics: {diagnostics:?}"
    );
}

#[test]
fn parser_accepts_const_arithmetic_in_ranges_and_lengths() {
    let source = "struct Buf<const N: i64> { data: [N + 1]i64 }\n\
        fn get<const N: i64>(buf: Buf<N>, idx: i64[0..N - 1]) -> i64 { return buf.data[idx] }\n\
        fn tail<const N: i64>(xs: [N - 1]i64, idx: i64[1..N]) -> i64 { return xs[idx - 1] }\n\
        fn main() { }\n";
    assert_eq!(parser_codes(source).len(), 0);
    let ty = TypeExpr::parse_text("i64[1..N - 1]").expect("parse symbolic arithmetic range");
    assert_eq!(ty.render(), "i64[1..N - 1]");
    let arr = TypeExpr::parse_text("[N + 1]i64").expect("parse symbolic arithmetic array");
    assert_eq!(arr.render(), "[N + 1]i64");
    let folded =
        TypeExpr::parse_text("i64[1 + 1..2 + 3]").expect("parse constant arithmetic range");
    assert_eq!(folded.render(), "i64[2..5]");
}

#[test]
fn parser_rejects_chained_and_missing_const_arithmetic() {
    for annotation in [
        "i64[0..N + 1 + 2]",
        "[N + 1 + 2]i64",
        "i64[0..N +]",
        "[-1]i64",
    ] {
        let source = format!("fn f(x: {annotation}) {{ }} fn main() {{ }}");
        let found = parser_codes(&source);
        assert!(
            found.iter().any(|code| code == "E0444"),
            "expected E0444 for `{annotation}`, got {found:?}"
        );
    }
}

#[test]
fn monomorphization_evaluates_const_arithmetic() {
    let source = "struct Buf<const N: i64> { data: [N + 1]i64 }\n\
        fn get<const N: i64>(buf: Buf<N>, idx: i64[0..N - 1]) -> i64 { return buf.data[idx] }\n\
        fn main() {\n\
            let b: Buf<4> = Buf::<4> { data: [1, 2, 3, 4, 5] };\n\
            print_i64(get::<4>(b, 2));\n\
        }\n";
    let program = match load_program(source, "test.bplus") {
        Ok(program) => program,
        Err(diagnostics) => panic!("load failed: {diagnostics:?}"),
    };
    let mut found_buf = false;
    let mut found_get = false;
    for item in program.items() {
        match &item.kind {
            ItemKind::Struct(item_struct) if item_struct.name == "Buf__4" => {
                assert_eq!(item_struct.fields[0].ty.render(), "[5]i64");
                found_buf = true;
            }
            ItemKind::Function(function) if function.name == "get__4" => {
                assert_eq!(function.params[0].ty.render(), "Buf__4");
                assert_eq!(function.params[1].ty.render(), "i64[0..3]");
                found_get = true;
            }
            _ => {}
        }
    }
    assert!(
        found_buf && found_get,
        "expected monomorphized Buf__4 and get__4"
    );
}

#[test]
fn monomorphization_rejects_invalid_const_arithmetic() {
    let bad_range = "fn get<const N: i64>(idx: i64[0..N - 5]) -> i64 { return idx }\n\
        fn main() { print_i64(get::<4>(0)) }\n";
    let Err(diagnostics) = load_program(bad_range, "test.bplus") else {
        panic!("expected invalid resolved arithmetic range failure");
    };
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id() == "E0444"),
        "diagnostics: {diagnostics:?}"
    );
    let bad_length = "fn make<const N: i64>() -> [N - 5]i64 { return [0] }\n\
        fn main() { let xs: [0]i64 = make::<4>(); print_i64(xs[0]) }\n";
    let Err(diagnostics) = load_program(bad_length, "test.bplus") else {
        panic!("expected negative const array length failure");
    };
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message().contains("non-negative integer")),
        "diagnostics: {diagnostics:?}"
    );
}

#[test]
fn parser_accepts_bounded_bytes_types_and_renders_them() {
    let source = "fn read(data: Bytes<4..8>) -> i64 { return data[0] as i64 }\n\
        fn tail(data: Bytes<64..>) -> i64 { return data[0] as i64 }\n\
        fn main() { }\n";
    assert_eq!(parser_codes(source).len(), 0);
    let bounded = TypeExpr::bounded_bytes(4, Some(8));
    assert_eq!(bounded.as_bounded_bytes(), Some((4, Some(8))));
    assert_eq!(bounded.render(), "Bytes<4..8>");
    let unbounded_max = TypeExpr::bounded_bytes(64, None);
    assert_eq!(unbounded_max.render(), "Bytes<64..>");
    for annotation in ["Bytes<0..8>", "Bytes<8..4>"] {
        let source = format!("fn f(x: {annotation}) {{ }} fn main() {{ }}");
        let found = parser_codes(&source);
        assert!(
            found.iter().any(|code| code == "E0444"),
            "expected E0444 for `{annotation}`, got {found:?}"
        );
    }
}
