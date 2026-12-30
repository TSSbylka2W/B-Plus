use super::{loop_body, slice_element, slice_lookup};
use crate::decoder_guard::{literal_candidates, operator_for, type_compatible};
use crate::verify_pool_types::CodeLanguage;

#[test]
fn forbids_arithmetic_on_slices_and_structs() {
    assert_eq!(operator_for("&[u32]"), "");
    assert_eq!(operator_for("&mut [u8]"), "");
    assert_eq!(operator_for("Packet"), "");
    assert_eq!(operator_for("i64"), " + ");
    assert_eq!(operator_for("bool"), " == ");
    assert_eq!(literal_candidates("Packet").len(), 0);
    assert_eq!(literal_candidates("&[u8]").len(), 0);
    assert!(!type_compatible("&[u8]", "i64"));
    assert!(type_compatible("i64", "i64"));
}

#[test]
fn extracts_slice_element_from_rust_and_bplus_types() {
    assert_eq!(slice_element("&[u8]"), Some("u8"));
    assert_eq!(slice_element("&mut [u32]"), Some("u32"));
    assert_eq!(slice_element("&[u64; 4]"), Some("u64"));
    assert_eq!(slice_element("[8]i64"), Some("i64"));
    assert_eq!(slice_element("Packet"), None);
}

#[test]
fn generates_safe_indexing_and_bitwise_loop_bodies() {
    let lookup = slice_lookup(
        "buffer",
        "&[u32]",
        "index",
        "i64",
        "i64",
        CodeLanguage::Rust,
    );
    assert_eq!(
        lookup.as_deref(),
        Some("*buffer.get(index as usize).unwrap_or(&0) as i64")
    );
    let loop_code = loop_body("buffer", "&mut [u32]", "u32", CodeLanguage::Rust);
    assert!(loop_code.as_deref().is_some_and(|code| {
        code.contains("while index < buffer.len()")
            && code.contains("acc += buffer[index]")
            && !code.contains(" + buffer")
    }));
    let bplus = slice_lookup(
        "buffer",
        "&mut [8]i64",
        "index",
        "i64",
        "i64",
        CodeLanguage::BPlus,
    );
    assert_eq!(bplus.as_deref(), Some("buffer[index]"));
}
