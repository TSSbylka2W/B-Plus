use super::{header_text, parse_contract};

#[test]
fn parses_nested_generic_and_array_signatures() {
    let contract = parse_contract(
        "pub fn transform(pairs: Vec<(i64, u8)>, buf: &[u8; 5], data: [usize; 4]) -> [usize; 5]",
    );
    assert_eq!(contract.name, "transform");
    assert_eq!(contract.params.len(), 3);
    assert_eq!(
        contract.params[0],
        ("pairs".to_owned(), "Vec<(i64, u8)>".to_owned())
    );
    assert_eq!(
        contract.params[1],
        ("buf".to_owned(), "&[u8; 5]".to_owned())
    );
    assert_eq!(
        contract.params[2],
        ("data".to_owned(), "[usize; 4]".to_owned())
    );
    assert_eq!(contract.return_type, "[usize; 5]");
}

#[test]
fn parses_function_pointer_parameter_and_mut_name() {
    let contract = parse_contract("pub fn apply(mut callback: fn(i64) -> i64, value: i64) -> i64");
    assert_eq!(contract.params[0].0, "callback");
    assert_eq!(contract.params[0].1, "fn(i64) -> i64");
    assert_eq!(contract.return_type, "i64");
}

#[test]
fn header_keeps_semicolons_inside_array_and_generics() {
    let header =
        header_text("pub fn scan<const N: usize>(data: &[u8; N]) -> [usize; 5] { let value = 1; }");
    assert_eq!(
        header,
        "pub fn scan<const N: usize>(data: &[u8; N]) -> [usize; 5]"
    );
    let bplus = header_text("fn work(buffer: [8]i64) -> i64\n    return 0\n}");
    assert_eq!(bplus, "fn work(buffer: [8]i64) -> i64");
}
