use crate::line_index::{LineColumn, LineIndex};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceFile {
    id: u32,
    path: String,
    text: String,
    line_index: LineIndex,
}

impl SourceFile {
    #[must_use]
    pub fn new(id: u32, path: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let line_index = LineIndex::new(&text);
        Self {
            id,
            path: path.into(),
            text,
            line_index,
        }
    }

    #[must_use]
    pub const fn id(&self) -> u32 {
        self.id
    }

    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub const fn line_index(&self) -> &LineIndex {
        &self.line_index
    }

    #[must_use]
    pub fn position(&self, offset: u32) -> LineColumn {
        self.line_index.position(offset)
    }

    #[must_use]
    pub fn line_text(&self, line: u32) -> Option<&str> {
        let (start, end) = self.line_index.line_range(line)?;
        let slice = self.text.as_bytes().get(start..end)?;
        std::str::from_utf8(slice).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::SourceFile;

    #[test]
    fn exposes_lines_and_positions() {
        let file = SourceFile::new(7, "main.bplus", "let x = 1\nlet y = 2\n");
        assert_eq!(file.id(), 7);
        assert_eq!(file.path(), "main.bplus");
        assert_eq!(file.line_text(2), Some("let y = 2"));
        assert_eq!(file.position(12).line(), 2);
        assert_eq!(file.line_text(99), None);
    }
}
