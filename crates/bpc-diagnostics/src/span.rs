use std::fmt;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SpanError {
    start: u32,
    end: u32,
}

impl SpanError {
    #[must_use]
    pub const fn start(self) -> u32 {
        self.start
    }

    #[must_use]
    pub const fn end(self) -> u32 {
        self.end
    }
}

impl fmt::Display for SpanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "byte span end {} precedes start {}",
            self.end, self.start
        )
    }
}

impl std::error::Error for SpanError {}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ByteSpan {
    start: u32,
    end: u32,
}

impl ByteSpan {
    pub const fn try_new(start: u32, end: u32) -> Result<Self, SpanError> {
        if end < start {
            return Err(SpanError { start, end });
        }
        Ok(Self { start, end })
    }

    #[must_use]
    pub const fn saturating_new(start: u32, end: u32) -> Self {
        Self {
            start,
            end: if end < start { start } else { end },
        }
    }

    #[must_use]
    pub const fn start(self) -> u32 {
        self.start
    }

    #[must_use]
    pub const fn end(self) -> u32 {
        self.end
    }

    #[must_use]
    pub const fn len(self) -> u32 {
        self.end - self.start
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }

    #[must_use]
    pub const fn contains(self, offset: u32) -> bool {
        offset >= self.start && offset < self.end
    }

    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SourceSpan {
    file_id: u32,
    bytes: ByteSpan,
    line: u32,
    column: u32,
}

impl SourceSpan {
    pub const fn try_new(
        file_id: u32,
        start: u32,
        end: u32,
        line: u32,
        column: u32,
    ) -> Result<Self, SpanError> {
        let bytes = match ByteSpan::try_new(start, end) {
            Ok(bytes) => bytes,
            Err(error) => return Err(error),
        };
        Ok(Self {
            file_id,
            bytes,
            line,
            column,
        })
    }

    #[must_use]
    pub const fn file_id(self) -> u32 {
        self.file_id
    }

    #[must_use]
    pub const fn start(self) -> u32 {
        self.bytes.start()
    }

    #[must_use]
    pub const fn end(self) -> u32 {
        self.bytes.end()
    }

    #[must_use]
    pub const fn line(self) -> u32 {
        self.line
    }

    #[must_use]
    pub const fn column(self) -> u32 {
        self.column
    }

    #[must_use]
    pub const fn bytes(self) -> ByteSpan {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::{ByteSpan, SourceSpan};

    #[test]
    fn rejects_reversed_span() {
        assert!(ByteSpan::try_new(10, 4).is_err());
        assert!(SourceSpan::try_new(0, 10, 4, 1, 1).is_err());
    }

    #[test]
    fn merges_and_contains() {
        let left = ByteSpan::try_new(2, 5).expect("valid span");
        let right = ByteSpan::try_new(8, 12).expect("valid span");
        let merged = left.merge(right);
        assert_eq!(merged.start(), 2);
        assert_eq!(merged.end(), 12);
        assert_eq!(merged.len(), 10);
        assert!(merged.contains(11));
        assert!(!merged.contains(12));
        let source = SourceSpan::try_new(3, 2, 5, 1, 3).expect("valid source span");
        assert_eq!(source.file_id(), 3);
        assert_eq!(source.column(), 3);
    }
}
