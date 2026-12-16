use crate::explain::Entry;

pub const LAYOUT: &[Entry] = &[
    Entry {
        id: "E0320",
        title: "invalid layout attribute",
        stage: "layout",
        message: "unknown, duplicate or malformed layout attribute",
        help: "use #[repr(C)], #[packed] or #[align(N)] with a valid argument",
        example: "#[repr(Rust)] struct S { x: i64 }",
    },
    Entry {
        id: "E0321",
        title: "invalid alignment",
        stage: "layout",
        message: "alignment is not a power of two or lowers the natural alignment",
        help: "use a power of two in 1..=4096 and do not combine #[align] with #[packed]",
        example: "#[repr(C)] #[align(2)] struct S { x: u64 }",
    },
    Entry {
        id: "E0322",
        title: "layout overflow or recursion",
        stage: "layout",
        message: "struct layout size overflows 64-bit size or is recursive",
        help: "reduce the field size or break the cycle with a reference",
        example: "#[repr(C)] struct A { b: B }",
    },
    Entry {
        id: "E0323",
        title: "native struct non-i64 field",
        stage: "layout",
        message: "native struct fields must have type `i64`",
        help: "add #[repr(C)] or #[packed] to use other field types",
        example: "struct Bad { x: u32 }",
    },
    Entry {
        id: "E0324",
        title: "implicit endian conversion",
        stage: "type",
        message: "cannot implicitly convert between big-endian and native integers",
        help: "use an explicit cast such as `x as be_u32` or `x as u32`",
        example: "fn f(x: be_u32) -> u32 { return x }",
    },
];
