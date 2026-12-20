pub(super) fn is_vector_type_name(name: &str) -> bool {
    let Some((base, count)) = name.split_once('x') else {
        return false;
    };
    let element = match base {
        "i8" | "u8" => 1_u64,
        "i16" | "u16" => 2,
        "i32" | "u32" => 4,
        "i64" | "u64" => 8,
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
