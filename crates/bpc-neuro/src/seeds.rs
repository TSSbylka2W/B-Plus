pub const SPECIALS: [&str; 8] = [
    "<pad>",
    "<bos>",
    "<eos>",
    "<ctx>",
    "<err>",
    "<fix>",
    "<code_in>",
    "<code_out>",
];

pub const KEYWORDS: &[&str] = &[
    "fn",
    "let",
    "var",
    "const",
    "mut",
    "return",
    "if",
    "else",
    "while",
    "for",
    "in",
    "loop",
    "break",
    "continue",
    "match",
    "when",
    "otherwise",
    "then",
    "struct",
    "enum",
    "trait",
    "impl",
    "type",
    "import",
    "export",
    "from",
    "as",
    "pub",
    "priv",
    "static",
    "extern",
    "self",
    "this",
    "super",
    "true",
    "false",
    "null",
    "void",
    "bool",
    "string",
    "any",
    "comptime",
    "inline",
    "noinline",
    "unreachable",
    "panic",
    "sizeof",
    "alignof",
    "typeof",
    "ref",
    "deref",
    "defer",
    "errdefer",
    "orelse",
    "catch",
    "try",
    "and",
    "or",
    "not",
    "async",
    "await",
    "yield",
    "atomic",
    "volatile",
    "state",
    "entry",
    "on",
    "always",
    "parallel",
    "fire",
    "machine",
    "kernel",
    "pipeline",
    "forward",
    "run",
    "print",
    "free",
    "body",
    "step",
    "publish",
    "enter",
    "exit",
    "owned",
    "borrowed",
    "use",
    "metal",
    "cxx",
    "pure",
    "needs",
    "requires",
    "ensures",
    "decreases",
    "soma",
    "view",
    "resource",
    "pass",
    "read",
    "write",
    "shader",
    "format",
    "input",
    "output",
    "dispatch",
    "hot_path",
    "gpu",
    "init_alloc",
    "align",
    "plastic",
    "algebra",
    "total",
];

pub const TYPES: &[&str] = &[
    "u8x32",
    "i8x32",
    "u16x16",
    "i16x16",
    "u32x8",
    "i32x8",
    "f32x8",
    "u8x16",
    "i8x16",
    "i64x4",
    "u64x4",
    "f32x4",
    "f64x4",
    "BitPlane<256>",
    "BitPlane",
    "Aligned<64, ...>",
    "Aligned<64, T>",
    "Aligned<64,",
    "Aligned",
    "Bytes<64>",
    "Bytes<256>",
    "Bytes",
    "i8",
    "i16",
    "i32",
    "i64",
    "u8",
    "u16",
    "u32",
    "u64",
    "f32",
    "f64",
    "isize",
    "usize",
];

pub const EC_CODES: &str = "E0001 E0002 E0101 E0102 E0104 E0107 E0201 E0202 E0301 E0302 E0303 E0304 E0305 E0306 E0307 E0308 E0309 E0310 E0311 E0312 E0313 E0314 E0315 E0317 E0320 E0321 E0322 E0323 E0324 E0325 E0326 E0327 E0328 E0329 E0330 E0331 E0332 E0333 E0334 E0335 E0401 E0402 E0403 E0404 E0405 E0406 E0411 E0412 E0413 E0414 E0415 E0416 E0417 E0418 E0419 E0420 E0421 E0422 E0423 E0424 E0425 E0426 E0427 E0428 E0429 E0430 E0431 E0432 E0433 E0434 E0435 E0436 E0437 E0438 E0439 E0440 E0441 E0442 E0443 E0444 E0445 E0446 E0447 E0448 E0449 E0450 E0451 E0452 E0453 E0454 E0455 E0456 E0457 E0458 E0459 E0460 E0461 E0462 E0463 E0464 E0465 E0466 E0467 E0468 E0469 E0470 E0501 E0502 E0503 E0504 E0510 E0511 E0512 E0513 E0514 E0515 E0520 E0521 E0522 E0523 E0524 E0525 E0526 E0527 E0528 E0529 E0530 E0531 E0532 E0533 E0534 E0535 E0536 E0537 E0538 E0539 E0540 E0541 E0542 E0543 E0544 E0545 E0546 E0547 E0548 E0549 E0550 E0551 E0552 E0553 E0554 E0555 E0556 E0557 E0558 E0559 E0560 E0561 E0562 E0563 E0564 E0565 E0566 E0567 E0568 E0569 E0570 E0571 E0572 E0573 E0574 E0575 E0576 E0577 E0578 E0579 E0580 E0581 E0582 E0583 E0584 E0601 E0602 E0603 E0604 E0701 E0702";

pub const OPERATORS: &[&str] = &[
    "->", "=>", "::", "..", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "&=",
    "|=", "^=", "<<", ">>", "<<=", ">>=", "<256>", "<64,", "..=",
];

pub fn single_chars() -> Vec<String> {
    let mut out = Vec::new();
    for byte in 32_u8..=126 {
        out.push(char::from(byte).to_string());
    }
    out.push("\n".to_owned());
    out.push("\t".to_owned());
    out.push("\r".to_owned());
    out
}

pub fn seed_tokens() -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut push = |piece: &str| {
        if !piece.is_empty() && seen.insert(piece.to_owned()) {
            out.push(piece.to_owned());
        }
    };
    for special in SPECIALS {
        push(special);
    }
    for keyword in KEYWORDS {
        push(keyword);
    }
    for item in TYPES {
        push(item);
    }
    for code in EC_CODES.split_whitespace() {
        push(code);
    }
    for operator in OPERATORS {
        push(operator);
    }
    for ch in single_chars() {
        push(&ch);
    }
    out
}
