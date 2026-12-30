use crate::model::Node;
use crate::scanutil::{extract_enum_variants, line_of};
use std::fs;
use std::path::Path;

const TY: &str = "crates/bpc-typecheck/src/ty.rs";
const ATTRS: &str = "crates/bpc-typecheck/src/layout/attrs.rs";
const BUILDER: &str = "crates/bpc-typecheck/src/layout/builder.rs";
const ENUMS: &str = "crates/bpc-typecheck/src/layout/enums.rs";
const REORDER: &str = "crates/bpc-typecheck/src/layout/reorder.rs";
const GPU: &str = "crates/bpc-typecheck/src/layout/gpu.rs";
const VECTOR: &str = "crates/bpc-typecheck/src/vector_ty.rs";
const ELEMENT: &str = "crates/bpc-typecheck/src/vector_element.rs";

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap_or_default()
}

fn mark(source: &str, short: &str, rel: &str, needle: &str) -> String {
    line_of(source, needle).map_or_else(|| rel.to_owned(), |line| format!("{short}:{line}"))
}

fn variants(source: &str, name: &str) -> String {
    let list: Vec<String> = extract_enum_variants(source, name)
        .into_iter()
        .map(|(variant, _)| variant)
        .collect();
    if list.is_empty() {
        name.to_owned()
    } else {
        list.join("/")
    }
}

pub fn layout_passport_node(root: &Path) -> Option<Node> {
    let ty = read(root, TY);
    let attrs = read(root, ATTRS);
    if ty.is_empty() || attrs.is_empty() {
        return None;
    }
    let builder = read(root, BUILDER);
    let enums = read(root, ENUMS);
    let reorder = read(root, REORDER);
    let gpu = read(root, GPU);
    let vector = read(root, VECTOR);
    let element = read(root, ELEMENT);
    let mut lines = Vec::new();
    lines.push(format!(
        "L2 byte/alignment passport from Rust source: IntKind={} at {}",
        variants(&ty, "IntKind"),
        mark(&ty, "typecheck/ty.rs", TY, "pub enum IntKind")
    ));
    lines.push(format!(
        "IntKind size: I8/U8=1; I16/U16/BeU16=2; I32/U32/BeU32=4; I64/U64/BeU64=8 bytes; signed I*; big-endian Be* ({}; {})",
        mark(&ty, "typecheck/ty.rs", TY, "pub const fn bits"),
        mark(&ty, "typecheck/ty.rs", TY, "pub const fn size")
    ));
    lines.push(format!(
        "Ty={} at {}; VectorElement={} at {}",
        variants(&ty, "Ty"),
        mark(&ty, "typecheck/ty.rs", TY, "pub enum Ty"),
        variants(&element, "VectorElement"),
        mark(
            &element,
            "typecheck/vector_element.rs",
            ELEMENT,
            "pub enum VectorElement"
        )
    ));
    lines.push(format!(
        "base_layout ({}): Int(kind)=(kind.size,kind.size); F32=(4,4); F64/String/Ref/MutRef/Ptr/Null/Fn/Any/Named=(8,8); Bool=(1,1); Void/Never=(0,1); Vector=(lanes*element.size,16); [N]T=(N*elem.size,elem.align); unsized slice=(16,8)",
        mark(&attrs, "typecheck/layout/attrs.rs", ATTRS, "pub fn base_layout")
    ));
    lines.push(format!(
        "struct layout ({}): offset=align_up(cursor,field_align); natural_align=max(field aligns); struct_align=max(natural_align,1) or explicit align; size=align_up(cursor,struct_align); packed => align=1,size=cursor; explicit field offset overrides cursor",
        mark(&builder, "typecheck/layout/builder.rs", BUILDER, "fn field_layout")
    ));
    lines.push(format!(
        "field attrs ({}, {}): #[repr(C)], #[packed], #[align(N)] power-of-two 1..=4096, #[field/bounds]; E0321 invalid align / lowers natural align / packed+align; E0320 duplicate/unknown attr; E0322 recursive layout; E0323 field exceeds Bytes<N>",
        mark(&attrs, "typecheck/layout/attrs.rs", ATTRS, "pub fn parse_struct_attrs"),
        mark(&attrs, "typecheck/layout/attrs.rs", ATTRS, "fn parse_align")
    ));
    lines.push(format!(
        "auto-reorder ({}) when !is_view && !repr_c && !packed && align.none && field_size.none && no field offsets/attrs; order by size desc, align desc, hot access desc, source order",
        mark(&reorder, "typecheck/layout/reorder.rs", REORDER, "pub(super) fn reorderable")
    ));
    lines.push(format!(
        "enum layout ({}): unit enum=(size 8,align 8); payload variant base=align_up(8,max_align), max_align=max(8,field aligns), variant fields aligned up per natural align, size=align_up(max_end,max_align).max(8); recursion fallback (8,8)",
        mark(&enums, "typecheck/layout/enums.rs", ENUMS, "fn payload_layout")
    ));
    lines.push(format!(
        "vector/SIMD ({}, {}, {}): vector_bytes=lanes*element.size; lanes 1..=64 and total bytes 1..=256; f32xN/f64xN and integer xN; Bytes<N> => [N]u8; BitPlane<16>/<32>/<256> => U8x16/U8x32; BitPlane<8/16/32/64> => U8/U16/U32/U64; big-endian vector element rejected",
        mark(&vector, "typecheck/vector_ty.rs", VECTOR, "pub fn vector_bytes"),
        mark(&vector, "typecheck/vector_ty.rs", VECTOR, "pub fn valid_vector_lanes"),
        mark(&vector, "typecheck/vector_ty.rs", VECTOR, "pub fn builtin_type")
    ));
    lines.push(format!(
        "GPU layout rules ({}): #[repr(C)] required (E0327); #[packed] forbidden (E0325); field offset/size/align must equal natural HLSL layout; top element size nonzero and multiple of 16 bytes",
        mark(&gpu, "typecheck/layout/gpu.rs", GPU, "pub fn validate_gpu_struct")
    ));
    let body = lines.join("\n");
    Some(Node::new(
        "types-layout-passport",
        2,
        "Type byte/alignment passport (Ty, IntKind, structs, enums, vectors, GPU)",
        &[
            "types",
            "layout",
            "memory",
            "alignment",
            "byte-map",
            "passport",
            "sizeof",
            "autosync",
            "ty",
            "layoutengine",
        ],
        &body,
    ))
}
