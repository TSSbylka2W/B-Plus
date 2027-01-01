use super::push;

pub(super) fn add_strings(out: &mut Vec<(String, String)>) {
    let delimiters = [',', ';', ':', '|', ' '];
    for index in 0..30_u32 {
        let delimiter = delimiters[usize::try_from(index % 5).unwrap_or(0)];
        let code = format!(
            "pub fn field_count(input: &str) -> usize {{\n    input.split('{delimiter}').filter(|part| !part.trim().is_empty()).count()\n}}\n"
        );
        push(
            out,
            "pub fn field_count(input: &str) -> usize",
            &format!("split string by '{delimiter}' and count non-empty trimmed fields"),
            code,
        );
        let code =
            "pub fn parse_trimmed(input: &str) -> Option<i64> {\n    input.trim().parse::<i64>().ok()\n}\n"
                .to_owned();
        push(
            out,
            "pub fn parse_trimmed(input: &str) -> Option<i64>",
            &format!("trim whitespace and parse signed integer variant {index} without allocation"),
            code,
        );
        let needle = u8::try_from((index * 11) % 200).unwrap_or(0);
        let code = format!(
            "pub fn byte_count(input: &str) -> usize {{\n    input.bytes().filter(|byte| *byte >= {needle}).count()\n}}\n"
        );
        push(
            out,
            "pub fn byte_count(input: &str) -> usize",
            &format!("count bytes greater or equal to {needle} using str::bytes"),
            code,
        );
    }
}
