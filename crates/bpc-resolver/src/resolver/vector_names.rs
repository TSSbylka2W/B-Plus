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

fn valid_lanes(lanes: u8, element: u64) -> bool {
    if lanes == 0 || lanes > 64 {
        return false;
    }
    u64::from(lanes)
        .checked_mul(element)
        .is_some_and(|bytes| bytes > 0 && bytes <= 256)
}

pub(super) fn is_vector_type_name(name: &str) -> bool {
    if let Some(inner) = name
        .strip_prefix("Simd<")
        .and_then(|text| text.strip_suffix('>'))
    {
        let Some((base, count)) = inner.split_once(',') else {
            return false;
        };
        let Some(element) = element_size(base.trim()) else {
            return false;
        };
        let Ok(lanes) = count.trim().parse::<u8>() else {
            return false;
        };
        return valid_lanes(lanes, element);
    }
    let Some((base, count)) = name.split_once('x') else {
        return false;
    };
    let Some(element) = element_size(base) else {
        return false;
    };
    let Ok(lanes) = count.parse::<u8>() else {
        return false;
    };
    valid_lanes(lanes, element)
}

fn element_size(base: &str) -> Option<u64> {
    match base {
        "i8" | "u8" => Some(1),
        "i16" | "u16" => Some(2),
        "i32" | "u32" | "f32" => Some(4),
        "i64" | "u64" | "f64" => Some(8),
        _ => None,
    }
}
