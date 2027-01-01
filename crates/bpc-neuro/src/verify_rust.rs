use crate::verify_pool_types::{VerifyDiagnostic, diagnostic_item};

fn push_syntax(out: &mut Vec<VerifyDiagnostic>, code: &str, message: &str, at: usize) {
    let pos = u32::try_from(at).unwrap_or(u32::MAX);
    out.push(diagnostic_item(
        code,
        message,
        pos,
        pos.saturating_add(1),
        true,
    ));
}

fn check_pair(stack: &mut Vec<u8>, close: u8, at: usize, out: &mut Vec<VerifyDiagnostic>) {
    let expected = match close {
        b')' => b'(',
        b']' => b'[',
        b'}' => b'{',
        _ => 0,
    };
    match stack.pop() {
        Some(open) if open == expected => {}
        _ => push_syntax(out, "E-SYNTAX", "mismatched closing delimiter", at),
    }
}

pub fn check_rust_syntax(source: &str) -> Vec<VerifyDiagnostic> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut stack = Vec::new();
    let mut index = 0_usize;
    let mut in_line_comment = false;
    let mut block_comment_depth = 0_u32;
    while index < bytes.len() && out.len() < 16 {
        if in_line_comment {
            if bytes[index] == b'\n' {
                in_line_comment = false;
            }
            index += 1;
            continue;
        }
        if block_comment_depth > 0 {
            if bytes.get(index..index + 2) == Some(b"/*") {
                block_comment_depth += 1;
                index += 2;
                continue;
            }
            if bytes.get(index..index + 2) == Some(b"*/") {
                block_comment_depth -= 1;
                index += 2;
                continue;
            }
            index += 1;
            continue;
        }
        let byte = bytes[index];
        if bytes.get(index..index + 2) == Some(b"//") {
            in_line_comment = true;
            index += 2;
            continue;
        }
        if bytes.get(index..index + 2) == Some(b"/*") {
            block_comment_depth = 1;
            index += 2;
            continue;
        }
        if byte == b'"' {
            index += 1;
            let mut closed = false;
            while index < bytes.len() {
                if bytes[index] == b'\\' {
                    index += 2;
                    continue;
                }
                if bytes[index] == b'"' {
                    closed = true;
                    index += 1;
                    break;
                }
                index += 1;
            }
            if !closed {
                push_syntax(&mut out, "E-STRING", "unterminated string literal", index);
            }
            continue;
        }
        if byte == b'\'' {
            let next = bytes.get(index + 1).copied().unwrap_or(0);
            let after = bytes.get(index + 2).copied().unwrap_or(0);
            if after == b'\'' || next == b'\\' {
                index += if next == b'\\' { 4 } else { 3 };
                continue;
            }
        }
        match byte {
            b'(' | b'[' | b'{' => stack.push(byte),
            b')' | b']' | b'}' => check_pair(&mut stack, byte, index, &mut out),
            _ => {}
        }
        index += 1;
    }
    if block_comment_depth > 0 {
        push_syntax(
            &mut out,
            "E-COMMENT",
            "unterminated block comment",
            bytes.len(),
        );
    }
    if let Some(open) = stack.pop() {
        let message = match open {
            b'(' => "unclosed parenthesis",
            b'[' => "unclosed bracket",
            _ => "unclosed brace",
        };
        push_syntax(&mut out, "E-DELIM", message, bytes.len());
    }
    out
}
