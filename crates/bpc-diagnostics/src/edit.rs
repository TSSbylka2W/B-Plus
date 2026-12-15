use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Edit {
    start: u32,
    end: u32,
    replacement: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EditError {
    message: &'static str,
}

impl EditError {
    #[must_use]
    pub const fn message(self) -> &'static str {
        self.message
    }
}

impl fmt::Display for EditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for EditError {}

impl Edit {
    pub fn try_new(
        start: u32,
        end: u32,
        replacement: impl Into<String>,
    ) -> Result<Self, EditError> {
        if end < start {
            return Err(EditError {
                message: "edit end precedes start",
            });
        }
        Ok(Self {
            start,
            end,
            replacement: replacement.into(),
        })
    }

    #[must_use]
    pub const fn start(&self) -> u32 {
        self.start
    }

    #[must_use]
    pub const fn end(&self) -> u32 {
        self.end
    }

    #[must_use]
    pub fn replacement(&self) -> &str {
        &self.replacement
    }

    #[must_use]
    pub const fn overlaps(&self, other: &Self) -> bool {
        self.start < other.end && other.start < self.end
    }
}

#[cfg(test)]
mod tests {
    use super::Edit;

    #[test]
    fn validates_range_and_overlap() {
        assert!(Edit::try_new(5, 3, "x").is_err());
        let first = Edit::try_new(0, 4, "a").expect("valid edit");
        let second = Edit::try_new(4, 6, "b").expect("valid edit");
        let third = Edit::try_new(3, 5, "c").expect("valid edit");
        assert!(!first.overlaps(&second));
        assert!(first.overlaps(&third));
        assert_eq!(first.replacement(), "a");
    }
}
