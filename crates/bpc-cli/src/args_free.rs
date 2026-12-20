#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FreeOptions {
    pub flat: bool,
    pub base: Option<u64>,
    pub entry: Option<String>,
}

pub fn parse_base(value: &str) -> Result<u64, String> {
    let clean = value.replace('_', "");
    let parsed = clean
        .strip_prefix("0x")
        .or_else(|| clean.strip_prefix("0X"))
        .map_or_else(
            || {
                clean
                    .strip_prefix("0b")
                    .or_else(|| clean.strip_prefix("0B"))
                    .map_or_else(
                        || clean.parse::<u64>(),
                        |binary| u64::from_str_radix(binary, 2),
                    )
            },
            |hex| u64::from_str_radix(hex, 16),
        );
    parsed.map_err(|_| {
        format!("invalid load address `{value}` (expected decimal, 0x hex, or 0b binary)")
    })
}

pub fn parse_entry(value: &str) -> Result<String, String> {
    let valid = !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_');
    if valid {
        Ok(value.to_owned())
    } else {
        Err(format!("invalid entry function name `{value}`"))
    }
}
