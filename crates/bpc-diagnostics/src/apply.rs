use crate::edit::Edit;
use crate::fix::Fix;
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ApplyError {
    message: &'static str,
}

impl ApplyError {
    const fn new(message: &'static str) -> Self {
        Self { message }
    }

    #[must_use]
    pub const fn message(self) -> &'static str {
        self.message
    }
}

impl fmt::Display for ApplyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for ApplyError {}

impl Fix {
    pub fn apply(&self, source: &str) -> Result<String, ApplyError> {
        apply_edits(source, self.edits())
    }
}

pub fn apply_edits(source: &str, edits: &[Edit]) -> Result<String, ApplyError> {
    let mut ordered = Vec::with_capacity(edits.len());
    for edit in edits {
        let start = offset(edit.start())?;
        let end = offset(edit.end())?;
        if end > source.len() {
            return Err(ApplyError::new("edit range is outside the source"));
        }
        if !source.is_char_boundary(start) || !source.is_char_boundary(end) {
            return Err(ApplyError::new("edit range splits a UTF-8 character"));
        }
        ordered.push((edit, start, end));
    }
    ordered.sort_by_key(|(_, start, end)| (*start, *end));
    for pair in ordered.windows(2) {
        ensure_separated(pair[0], pair[1])?;
    }
    let mut output = source.to_owned();
    for (edit, start, end) in ordered.into_iter().rev() {
        output.replace_range(start..end, edit.replacement());
    }
    Ok(output)
}

fn offset(value: u32) -> Result<usize, ApplyError> {
    usize::try_from(value).map_err(|_| ApplyError::new("edit offset does not fit in memory"))
}

fn ensure_separated(
    previous: (&Edit, usize, usize),
    current: (&Edit, usize, usize),
) -> Result<(), ApplyError> {
    let (_, previous_start, previous_end) = previous;
    let (_, current_start, current_end) = current;
    if previous_end > current_start {
        return Err(ApplyError::new("fix edits overlap"));
    }
    if previous_start == current_start
        && previous_end == previous_start
        && current_end == current_start
    {
        return Err(ApplyError::new("fix inserts twice at the same position"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::apply_edits;
    use crate::edit::Edit;
    use crate::fix::{Fix, FixSafety};

    #[test]
    fn applies_replacements_insertions_and_deletions() {
        let source = "let x = 1;\nlet y = 2;\n";
        let edits = vec![
            Edit::try_new(8, 9, "10").expect("valid edit"),
            Edit::try_new(4, 4, "mut ").expect("valid edit"),
            Edit::try_new(11, 21, "").expect("valid edit"),
        ];
        let fixed = apply_edits(source, &edits).expect("apply edits");
        assert_eq!(fixed, "let mut x = 10;\n\n");
    }

    #[test]
    fn applies_fix_and_rejects_invalid_ranges() {
        let edit = Edit::try_new(0, 1, "b").expect("valid edit");
        let fix = Fix::try_new("rename", FixSafety::Safe, vec![edit]).expect("valid fix");
        assert_eq!(fix.apply("abc").expect("apply fix"), "bbc");
        let outside = Edit::try_new(0, 9, "x").expect("valid edit");
        assert!(apply_edits("abc", &[outside]).is_err());
        let overlap_left = Edit::try_new(0, 3, "x").expect("valid edit");
        let overlap_right = Edit::try_new(2, 4, "y").expect("valid edit");
        assert!(apply_edits("abcd", &[overlap_left, overlap_right]).is_err());
        let first_insert = Edit::try_new(1, 1, "x").expect("valid edit");
        let second_insert = Edit::try_new(1, 1, "y").expect("valid edit");
        assert!(apply_edits("abc", &[first_insert, second_insert]).is_err());
    }

    #[test]
    fn rejects_utf8_boundary_split() {
        let edit = Edit::try_new(1, 2, "x").expect("valid edit");
        assert!(apply_edits("é", &[edit]).is_err());
    }
}
