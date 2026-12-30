use bpc_diagnostics::{ByteSpan, Diagnostic, Severity, Stage};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scan {
    Code,
    LineComment,
    BlockComment(u32),
    String,
    Char,
}

fn homoglyph(character: char) -> bool {
    character.is_alphabetic() && !character.is_ascii()
}

fn diagnostic(file: &str, span: ByteSpan, character: char) -> Option<Diagnostic> {
    let code = u32::from(character);
    let message = if homoglyph(character) {
        format!(
            "non-ASCII homoglyph `{character}` (U+{code:04X}) in code or identifier is forbidden; use ASCII"
        )
    } else {
        format!(
            "non-ASCII character `{character}` (U+{code:04X}) outside string literals and comments is forbidden"
        )
    };
    Diagnostic::try_new("E0573", Severity::Error, Stage::Frontend, message)
        .ok()
        .map(|item| {
            item.with_file(file.to_owned())
                .with_span(span)
                .with_help("replace it with the ASCII equivalent: only string/char literals and comments may contain non-ASCII characters")
        })
}

pub fn check_source(source: &str, file: &str) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let bytes = source.as_bytes();
    let mut index = usize::from(bytes.starts_with(&[0xEF, 0xBB, 0xBF])) * 3;
    let mut state = Scan::Code;
    while index < bytes.len() {
        let byte = bytes[index];
        match state {
            Scan::Code => match byte {
                b'/' if bytes.get(index + 1) == Some(&b'/') => {
                    state = Scan::LineComment;
                    index += 2;
                }
                b'/' if bytes.get(index + 1) == Some(&b'*') => {
                    state = Scan::BlockComment(1);
                    index += 2;
                }
                b'"' => {
                    state = Scan::String;
                    index += 1;
                }
                b'\'' => {
                    state = Scan::Char;
                    index += 1;
                }
                b'\n' | b'\r' => index += 1,
                _ if byte >= 0x80 => {
                    if let Some(character) = source[index..].chars().next() {
                        let end = index + character.len_utf8();
                        let span = ByteSpan::saturating_new(
                            u32::try_from(index).unwrap_or(u32::MAX),
                            u32::try_from(end).unwrap_or(u32::MAX),
                        );
                        if let Some(item) = diagnostic(file, span, character) {
                            out.push(item);
                        }
                        index = end;
                    } else {
                        index += 1;
                    }
                }
                _ => index += 1,
            },
            Scan::LineComment => {
                if byte == b'\n' {
                    state = Scan::Code;
                }
                index += 1;
            }
            Scan::BlockComment(depth) => {
                if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
                    state = Scan::BlockComment(depth.saturating_add(1));
                    index += 2;
                } else if byte == b'*' && bytes.get(index + 1) == Some(&b'/') {
                    state = if depth <= 1 {
                        Scan::Code
                    } else {
                        Scan::BlockComment(depth - 1)
                    };
                    index += 2;
                } else {
                    index += 1;
                }
            }
            Scan::String => {
                if byte == b'\\' {
                    index += 2;
                } else {
                    if byte == b'"' || byte == b'\n' {
                        state = Scan::Code;
                    }
                    index += 1;
                }
            }
            Scan::Char => {
                if byte == b'\\' {
                    index += 2;
                } else {
                    if byte == b'\'' || byte == b'\n' {
                        state = Scan::Code;
                    }
                    index += 1;
                }
            }
        }
    }
    out
}
