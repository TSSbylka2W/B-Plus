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
