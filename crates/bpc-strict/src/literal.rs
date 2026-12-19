use bpc_typecheck::{IntKind, Ty};

pub fn parse_integer(text: &str) -> Option<u128> {
    let cleaned: String = text.chars().filter(|ch| *ch != '_').collect();
    let (radix, prefix_len) = match cleaned.get(..2).map(str::to_ascii_lowercase).as_deref() {
        Some("0x") => (16_u32, 2),
        Some("0b") => (2_u32, 2),
        Some("0o") => (8_u32, 2),
        _ => (10_u32, 0),
    };
    let digits = cleaned.get(prefix_len..)?;
    u128::from_str_radix(digits, radix).ok()
}

pub fn integer_limit(kind: IntKind, negative: bool) -> u128 {
    match kind {
        IntKind::I8 => {
            if negative {
                128
            } else {
                127
            }
        }
        IntKind::I16 => {
            if negative {
                32_768
            } else {
                32_767
            }
        }
        IntKind::I32 => {
            if negative {
                2_147_483_648
            } else {
                2_147_483_647
            }
        }
        IntKind::I64 => {
            if negative {
                9_223_372_036_854_775_808
            } else {
                9_223_372_036_854_775_807
            }
        }
        IntKind::U8 => 255,
        IntKind::U16 | IntKind::BeU16 => 65_535,
        IntKind::U32 | IntKind::BeU32 => 4_294_967_295,
        IntKind::U64 | IntKind::BeU64 => u64::MAX.into(),
    }
}

pub fn int_kind(ty: &Ty) -> Option<IntKind> {
    match ty {
        Ty::Int(kind) => Some(*kind),
        _ => None,
    }
}
