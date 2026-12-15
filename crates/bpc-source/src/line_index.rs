#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LineColumn {
    line: u32,
    column: u32,
}

impl LineColumn {
    #[must_use]
    pub const fn try_new(line: u32, column: u32) -> Option<Self> {
        if line == 0 || column == 0 {
            return None;
        }
        Some(Self { line, column })
    }

    #[must_use]
    pub const fn line(self) -> u32 {
        self.line
    }

    #[must_use]
    pub const fn column(self) -> u32 {
        self.column
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LineIndex {
    line_starts: Vec<u32>,
}

impl LineIndex {
    #[must_use]
    pub fn new(text: &str) -> Self {
        let mut line_starts = vec![0_u32];
        for (index, byte) in text.bytes().enumerate() {
            if byte == b'\n' {
                let next = u32::try_from(index + 1).unwrap_or(u32::MAX);
                line_starts.push(next);
            }
        }
        Self { line_starts }
    }

    #[must_use]
    pub fn line_count(&self) -> u32 {
        u32::try_from(self.line_starts.len()).unwrap_or(u32::MAX)
    }

    #[must_use]
    pub fn position(&self, offset: u32) -> LineColumn {
        let index = self
            .line_starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1);
        let line_start = self.line_starts.get(index).copied().unwrap_or(0);
        LineColumn {
            line: u32::try_from(index + 1).unwrap_or(u32::MAX),
            column: offset.saturating_sub(line_start).saturating_add(1),
        }
    }

    #[must_use]
    pub fn line_range(&self, line: u32) -> Option<(usize, usize)> {
        let index = usize::try_from(line.checked_sub(1)?).ok()?;
        let start = usize::try_from(*self.line_starts.get(index)?).ok()?;
        let end = match self.line_starts.get(index + 1) {
            Some(next) => usize::try_from(*next).ok()?.saturating_sub(1),
            None => start,
        };
        Some((start, end))
    }

    #[must_use]
    pub fn line_starts(&self) -> &[u32] {
        &self.line_starts
    }
}

#[cfg(test)]
mod tests {
    use super::LineIndex;

    #[test]
    fn maps_offsets_to_lines_and_columns() {
        let index = LineIndex::new("abc\ndef\n");
        assert_eq!(index.line_count(), 3);
        let position = index.position(5);
        assert_eq!(position.line(), 2);
        assert_eq!(position.column(), 2);
        assert_eq!(index.line_range(1), Some((0, 3)));
        assert_eq!(index.position(0).line(), 1);
        assert_eq!(index.position(0).column(), 1);
    }
}
