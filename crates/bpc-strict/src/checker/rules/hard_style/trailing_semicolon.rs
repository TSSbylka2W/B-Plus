use bpc_diagnostics::{ByteSpan, Diagnostic, Edit, Fix, FixSafety, Severity, Stage};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scan {
    Code,
    LineComment,
    BlockComment(u32),
    String,
    Char,
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

const BLOCK_OTHER: u8 = 0;
const BLOCK_TRAIT: u8 = 1;
const BLOCK_IMPL: u8 = 2;

fn declaration_allowed(source: &str, line_start: usize, offset: usize, block: u8) -> bool {
    let line = source[line_start..offset].trim_start();
    if line.starts_with("type ") {
        return block == BLOCK_TRAIT || block == BLOCK_IMPL;
    }
    block == BLOCK_TRAIT
        && (line.starts_with("fn ")
            || line.starts_with("pure fn ")
            || line.starts_with("total fn "))
}

fn report(file: &str, out: &mut Vec<Diagnostic>, source: &str, offset: usize) {
    let start = u32::try_from(offset).unwrap_or(u32::MAX);
    let end = start.saturating_add(1);
    let span = ByteSpan::saturating_new(start, end);
    let line_start = source[..offset].rfind('\n').map_or(0, |index| index + 1);
    let line_end = source[offset..]
        .find(['\n', '\r'])
        .map_or(source.len(), |index| offset + index);
    let text = source[line_start..line_end].trim();
    let edit = Edit::try_new(start, end, "");
    let fix = edit.ok().and_then(|edit| {
        Fix::try_new("remove trailing semicolon", FixSafety::Safe, vec![edit]).ok()
    });
    if let Ok(diagnostic) = Diagnostic::try_new(
        "E0580",
        Severity::Error,
        Stage::Frontend,
        "trailing `;` on a statement is forbidden in B-Plus".to_owned(),
    ) {
        let mut diagnostic = diagnostic
            .with_file(file.to_owned())
            .with_span(span)
            .with_help("remove the trailing `;`: B-Plus statements end at the newline; `bpc fix --write` applies the safe fix automatically");
        if let Some(fix) = fix {
            diagnostic = diagnostic.with_fix(fix);
        }
        let _ = text;
        out.push(diagnostic);
    }
}

pub fn check_source(source: &str, file: &str) -> Vec<Diagnostic> {
    let bytes = source.as_bytes();
    let start = usize::from(bytes.starts_with(&[0xEF, 0xBB, 0xBF])) * 3;
    let mut scanner = Scanner {
        source,
        bytes,
        file,
        out: Vec::new(),
        state: Scan::Code,
        index: start,
        line_start: start,
        block_stack: Vec::new(),
        pending_block: BLOCK_OTHER,
        expect_for_paren: false,
        for_paren_depth: 0,
    };
    scanner.run();
    scanner.out
}

struct Scanner<'a> {
    source: &'a str,
    bytes: &'a [u8],
    file: &'a str,
    out: Vec<Diagnostic>,
    state: Scan,
    index: usize,
    line_start: usize,
    block_stack: Vec<u8>,
    pending_block: u8,
    expect_for_paren: bool,
    for_paren_depth: u32,
}

impl Scanner<'_> {
    fn run(&mut self) {
        while self.index < self.bytes.len() {
            let byte = self.bytes[self.index];
            match self.state {
                Scan::Code => self.code(byte),
                Scan::LineComment => self.line_comment(byte),
                Scan::BlockComment(depth) => self.block_comment(byte, depth),
                Scan::String => self.string(byte),
                Scan::Char => self.char_literal(byte),
            }
        }
    }

    fn code(&mut self, byte: u8) {
        if self.expect_for_paren {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                self.index += 1;
                return;
            }
            self.expect_for_paren = false;
            if byte == b'(' {
                self.for_paren_depth = 1;
                self.index += 1;
                return;
            }
        }
        if self.for_paren_depth > 0 {
            match byte {
                b'(' => self.for_paren_depth += 1,
                b')' => self.for_paren_depth -= 1,
                b'"' => {
                    self.state = Scan::String;
                    self.index += 1;
                    return;
                }
                b'\'' => {
                    self.state = Scan::Char;
                    self.index += 1;
                    return;
                }
                _ => {}
            }
            self.index += 1;
            return;
        }
        match byte {
            b'/' if self.bytes.get(self.index + 1) == Some(&b'/') => {
                self.state = Scan::LineComment;
                self.index += 2;
            }
            b'/' if self.bytes.get(self.index + 1) == Some(&b'*') => {
                self.state = Scan::BlockComment(1);
                self.index += 2;
            }
            b'"' => {
                self.state = Scan::String;
                self.index += 1;
            }
            b'\'' => {
                self.state = Scan::Char;
                self.index += 1;
            }
            b'\n' => {
                self.line_start = self.index + 1;
                self.index += 1;
                self.pending_block = BLOCK_OTHER;
            }
            b'{' => {
                self.block_stack.push(self.pending_block);
                self.pending_block = BLOCK_OTHER;
                self.index += 1;
            }
            b'}' => {
                self.block_stack.pop();
                self.index += 1;
            }
            b';' => {
                let block = self.block_stack.last().copied().unwrap_or(BLOCK_OTHER);
                let allowed = declaration_allowed(self.source, self.line_start, self.index, block);
                if !allowed {
                    report(self.file, &mut self.out, self.source, self.index);
                }
                self.index += 1;
            }
            byte if is_ident(byte) => {
                let start = self.index;
                while self.index < self.bytes.len() && is_ident(self.bytes[self.index]) {
                    self.index += 1;
                }
                let word = &self.source[start..self.index];
                if word == "for" {
                    self.expect_for_paren = true;
                } else if word == "trait" {
                    self.pending_block = BLOCK_TRAIT;
                } else if word == "impl" {
                    self.pending_block = BLOCK_IMPL;
                }
            }
            _ => self.index += 1,
        }
    }

    fn line_comment(&mut self, byte: u8) {
        if byte == b'\n' {
            self.state = Scan::Code;
            self.line_start = self.index + 1;
            self.pending_block = BLOCK_OTHER;
        }
        self.index += 1;
    }

    fn block_comment(&mut self, byte: u8, depth: u32) {
        if byte == b'/' && self.bytes.get(self.index + 1) == Some(&b'*') {
            self.state = Scan::BlockComment(depth.saturating_add(1));
            self.index += 2;
        } else if byte == b'*' && self.bytes.get(self.index + 1) == Some(&b'/') {
            self.state = if depth <= 1 {
                Scan::Code
            } else {
                Scan::BlockComment(depth - 1)
            };
            self.index += 2;
        } else {
            if byte == b'\n' {
                self.line_start = self.index + 1;
                self.pending_block = BLOCK_OTHER;
            }
            self.index += 1;
        }
    }

    fn string(&mut self, byte: u8) {
        if byte == b'\\' {
            self.index += 2;
        } else {
            if byte == b'"' || byte == b'\n' {
                self.state = Scan::Code;
                if byte == b'\n' {
                    self.line_start = self.index + 1;
                }
            }
            self.index += 1;
        }
    }

    fn char_literal(&mut self, byte: u8) {
        if byte == b'\\' {
            self.index += 2;
        } else {
            if byte == b'\'' || byte == b'\n' {
                self.state = Scan::Code;
                if byte == b'\n' {
                    self.line_start = self.index + 1;
                }
            }
            self.index += 1;
        }
    }
}
