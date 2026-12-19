use std::fmt;

pub fn write_escaped(output: &mut String, text: &str) -> fmt::Result {
    for character in text.chars() {
        write_escaped_char(output, character)?;
    }
    Ok(())
}

fn write_escaped_char(output: &mut String, character: char) -> fmt::Result {
    match character {
        '"' => output.push_str("\\\""),
        '\\' => output.push_str("\\\\"),
        '\n' => output.push_str("\\n"),
        '\r' => output.push_str("\\r"),
        '\t' => output.push_str("\\t"),
        '\u{08}' => output.push_str("\\b"),
        '\u{0c}' => output.push_str("\\f"),
        control if u32::from(control) < 0x20 => {
            use std::fmt::Write as _;
            write!(output, "\\u{:04x}", u32::from(control))?;
        }
        regular => output.push(regular),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::write_escaped;

    #[test]
    fn escapes_quotes_and_controls() {
        let mut output = String::new();
        write_escaped(&mut output, "a\"b\\c\n\u{1}привет").expect("write to string");
        assert_eq!(output, "a\\\"b\\\\c\\n\\u0001привет");
    }
}
