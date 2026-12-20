pub(super) fn is_builtin_type_name(name: &str) -> bool {
    if is_vector_type_name(name) {
        return true;
    }
    if let Some(value) = generic_arg(name, "Bytes") {
        return value > 0;
    }
    generic_arg(name, "BitPlane").is_some_and(|bits| {
        bits > 0 && bits.is_multiple_of(8) && matches!(bits / 8, 1 | 2 | 4 | 8 | 16 | 32)
    })
}

fn generic_arg(name: &str, base: &str) -> Option<u64> {
    let inner = name
        .strip_prefix(base)?
        .strip_prefix('<')?
        .strip_suffix('>')?;
    inner.parse::<u64>().ok()
}

pub(super) fn is_vector_type_name(name: &str) -> bool {
    let Some((base, count)) = name.split_once('x') else {
        return false;
    };
    let element = match base {
        "i8" | "u8" => 1_u64,
        "i16" | "u16" => 2,
        "i32" | "u32" | "f32" => 4,
        "i64" | "u64" | "f64" => 8,
        _ => return false,
    };
    let lanes: u8 = match count {
        "2" => 2,
        "4" => 4,
        "8" => 8,
        "16" => 16,
        "32" => 32,
        _ => return false,
    };
    matches!(u64::from(lanes).saturating_mul(element), 16 | 32)
}
