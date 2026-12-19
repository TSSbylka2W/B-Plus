use crate::source_file::SourceFile;
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceError {
    message: &'static str,
}

impl SourceError {
    const fn new(message: &'static str) -> Self {
        Self { message }
    }

    #[must_use]
    pub const fn message(self) -> &'static str {
        self.message
    }
}

impl fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for SourceError {}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    #[must_use]
    pub const fn new() -> Self {
        Self { files: Vec::new() }
    }

    pub fn add_file(
        &mut self,
        path: impl Into<String>,
        text: impl Into<String>,
    ) -> Result<u32, SourceError> {
        let path = path.into();
        if self.files.iter().any(|file| file.path() == path) {
            return Err(SourceError::new("source file is already registered"));
        }
        let id = u32::try_from(self.files.len())
            .map_err(|_| SourceError::new("source file limit exceeded"))?;
        self.files.push(SourceFile::new(id, path, text));
        Ok(id)
    }

    #[must_use]
    pub fn file(&self, id: u32) -> Option<&SourceFile> {
        let index = usize::try_from(id).ok()?;
        self.files.get(index)
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.files.len()
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::SourceMap;

    #[test]
    fn registers_and_rejects_duplicates() {
        let mut sources = SourceMap::new();
        let id = sources
            .add_file("a.bplus", "fn main() {}")
            .expect("new file");
        assert_eq!(id, 0);
        assert_eq!(sources.len(), 1);
        assert!(sources.add_file("a.bplus", "").is_err());
        assert_eq!(sources.file(0).map(|file| file.path()), Some("a.bplus"));
        assert!(sources.file(1).is_none());
    }
}
