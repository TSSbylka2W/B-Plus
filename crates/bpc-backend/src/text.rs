pub fn decode(text: &str) -> String {
    let mut chars = text.chars().peekable();
    let mut result = String::new();
    strip_prefix(&mut chars);
    let quote = match chars.peek().copied() {
        Some(quote @ ('"' | '\'')) => {
            let _ = chars.next();
            Some(quote)
        }
        _ => None,
    };
    while let Some(character) = chars.next() {
        if character == '\\' {
            push_escape(&mut chars, &mut result);
            continue;
        }
        if Some(character) == quote {
            continue;
        }
        result.push(character);
    }
    result
}

fn strip_prefix(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    let prefix = {
        let mut probe = chars.clone().take(2);
        matches!(probe.next(), Some('b' | 'B')) && matches!(probe.next(), Some('"' | '\''))
    };
    if prefix {
        let _ = chars.next();
    }
}

fn push_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, result: &mut String) {
    match chars.next() {
        Some('n') => result.push('\n'),
        Some('r') => result.push('\r'),
        Some('t') => result.push('\t'),
        Some('0') => result.push('\0'),
        Some('\\') => result.push('\\'),
        Some('"') => result.push('"'),
        Some('\'') => result.push('\''),
        Some('x') => {
            let mut value = 0_u32;
            let mut digits = 0;
            while digits < 2 {
                let Some(next) = chars.peek().copied() else {
                    break;
                };
                let Some(digit) = next.to_digit(16) else {
                    break;
                };
                let _ = chars.next();
                value = value * 16 + digit;
                digits += 1;
            }
            if let Some(character) = char::from_u32(value) {
                result.push(character);
            }
        }
        Some(other) => result.push(other),
        None => {}
    }
}
