use crate::edit::{Edit, EditError};
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum FixSafety {
    Safe,
    Unsafe,
}

impl FixSafety {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Safe => "safe",
            Self::Unsafe => "unsafe",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fix {
    title: String,
    safety: FixSafety,
    edits: Vec<Edit>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixError {
    message: &'static str,
}

impl FixError {
    #[must_use]
    pub const fn message(self) -> &'static str {
        self.message
    }
}

impl fmt::Display for FixError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for FixError {}

impl From<EditError> for FixError {
    fn from(error: EditError) -> Self {
        let message = match error.message() {
            "edit end precedes start" => "fix contains reversed edit range",
            _ => "fix contains invalid edit",
        };
        Self { message }
    }
}

impl Fix {
    pub fn try_new(
        title: impl Into<String>,
        safety: FixSafety,
        edits: Vec<Edit>,
    ) -> Result<Self, FixError> {
        let title = title.into();
        if title.is_empty() {
            return Err(FixError {
                message: "fix title is empty",
            });
        }
        ensure_non_overlapping(&edits)?;
        Ok(Self {
            title,
            safety,
            edits,
        })
    }

    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    #[must_use]
    pub const fn safety(&self) -> FixSafety {
        self.safety
    }

    #[must_use]
    pub fn edits(&self) -> &[Edit] {
        &self.edits
    }
}

fn ensure_non_overlapping(edits: &[Edit]) -> Result<(), FixError> {
    for (index, current) in edits.iter().enumerate() {
        for other in edits.iter().skip(index + 1) {
            if current.overlaps(other) {
                return Err(FixError {
                    message: "fix edits overlap",
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Fix, FixSafety};
    use crate::edit::Edit;

    #[test]
    fn rejects_overlapping_edits_and_empty_title() {
        let left = Edit::try_new(0, 5, "a").expect("valid edit");
        let right = Edit::try_new(3, 8, "b").expect("valid edit");
        assert!(Fix::try_new("", FixSafety::Safe, vec![left.clone()]).is_err());
        assert!(Fix::try_new("merge", FixSafety::Safe, vec![left, right]).is_err());
        let edit = Edit::try_new(0, 1, "x").expect("valid edit");
        let fix = Fix::try_new("drop", FixSafety::Unsafe, vec![edit]).expect("valid fix");
        assert_eq!(fix.safety().as_str(), "unsafe");
        assert_eq!(fix.edits().len(), 1);
    }
}
