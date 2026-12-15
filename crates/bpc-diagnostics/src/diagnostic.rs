use crate::fix::Fix;
use crate::severity::Severity;
use crate::span::ByteSpan;
use crate::stage::Stage;
use std::cmp::Ordering;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelatedInfo {
    file: String,
    span: ByteSpan,
    message: String,
}

impl RelatedInfo {
    pub fn try_new(
        file: impl Into<String>,
        span: ByteSpan,
        message: impl Into<String>,
    ) -> Result<Self, DiagnosticError> {
        let file = file.into();
        let message = message.into();
        if file.is_empty() || message.is_empty() {
            return Err(DiagnosticError::new(
                "related info requires file and message",
            ));
        }
        Ok(Self {
            file,
            span,
            message,
        })
    }

    #[must_use]
    pub fn file(&self) -> &str {
        &self.file
    }

    #[must_use]
    pub const fn span(&self) -> ByteSpan {
        self.span
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DiagnosticError {
    message: &'static str,
}

impl DiagnosticError {
    #[must_use]
    pub const fn new(message: &'static str) -> Self {
        Self { message }
    }

    #[must_use]
    pub const fn message(self) -> &'static str {
        self.message
    }
}

impl fmt::Display for DiagnosticError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for DiagnosticError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    id: String,
    severity: Severity,
    stage: Stage,
    message: String,
    file: Option<String>,
    span: Option<ByteSpan>,
    expected: Option<String>,
    found: Option<String>,
    help: Option<String>,
    fixes: Vec<Fix>,
    related: Vec<RelatedInfo>,
    docs: Vec<String>,
    trace_id: Option<String>,
}

impl Diagnostic {
    pub fn try_new(
        id: impl Into<String>,
        severity: Severity,
        stage: Stage,
        message: impl Into<String>,
    ) -> Result<Self, DiagnosticError> {
        let id = id.into();
        let message = message.into();
        if id.is_empty() || message.is_empty() {
            return Err(DiagnosticError::new("diagnostic requires id and message"));
        }
        Ok(Self {
            id,
            severity,
            stage,
            message,
            file: None,
            span: None,
            expected: None,
            found: None,
            help: None,
            fixes: Vec::new(),
            related: Vec::new(),
            docs: Vec::new(),
            trace_id: None,
        })
    }

    #[must_use]
    pub fn with_file(mut self, file: impl Into<String>) -> Self {
        self.file = Some(file.into());
        self
    }

    #[must_use]
    pub const fn with_span(mut self, span: ByteSpan) -> Self {
        self.span = Some(span);
        self
    }

    #[must_use]
    pub fn with_expected(mut self, expected: impl Into<String>) -> Self {
        self.expected = Some(expected.into());
        self
    }

    #[must_use]
    pub fn with_found(mut self, found: impl Into<String>) -> Self {
        self.found = Some(found.into());
        self
    }

    #[must_use]
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    #[must_use]
    pub fn with_fix(mut self, fix: Fix) -> Self {
        self.fixes.push(fix);
        self
    }

    #[must_use]
    pub fn with_related(mut self, related: RelatedInfo) -> Self {
        self.related.push(related);
        self
    }

    #[must_use]
    pub fn with_doc(mut self, doc: impl Into<String>) -> Self {
        self.docs.push(doc.into());
        self
    }

    #[must_use]
    pub fn with_trace_id(mut self, trace_id: impl Into<String>) -> Self {
        self.trace_id = Some(trace_id.into());
        self
    }

    pub fn validate(&self) -> Result<(), DiagnosticError> {
        if self.stage == Stage::Internal {
            return self.validate_internal();
        }
        if self.span.is_none() {
            return Err(DiagnosticError::new("diagnostic requires a span"));
        }
        if self.severity == Severity::Error && self.help.is_none() && self.fixes.is_empty() {
            return Err(DiagnosticError::new("error requires help or a fix"));
        }
        Ok(())
    }

    const fn validate_internal(&self) -> Result<(), DiagnosticError> {
        if self.trace_id.is_none() {
            return Err(DiagnosticError::new(
                "internal diagnostic requires trace_id",
            ));
        }
        if !self.fixes.is_empty() {
            return Err(DiagnosticError::new(
                "internal diagnostic must not carry fixes",
            ));
        }
        Ok(())
    }

    #[must_use]
    pub fn ordering_key(&self) -> (&str, u32, &str) {
        let file = self.file.as_deref().unwrap_or("");
        let start = self.span.map_or(0, ByteSpan::start);
        (file, start, &self.id)
    }

    #[must_use]
    pub fn cmp_deterministic(&self, other: &Self) -> Ordering {
        self.ordering_key().cmp(&other.ordering_key())
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.severity
    }

    #[must_use]
    pub const fn stage(&self) -> Stage {
        self.stage
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    #[must_use]
    pub fn file(&self) -> Option<&str> {
        self.file.as_deref()
    }

    #[must_use]
    pub const fn span(&self) -> Option<ByteSpan> {
        self.span
    }

    #[must_use]
    pub fn expected(&self) -> Option<&str> {
        self.expected.as_deref()
    }

    #[must_use]
    pub fn found(&self) -> Option<&str> {
        self.found.as_deref()
    }

    #[must_use]
    pub fn help(&self) -> Option<&str> {
        self.help.as_deref()
    }

    #[must_use]
    pub fn fixes(&self) -> &[Fix] {
        &self.fixes
    }

    #[must_use]
    pub fn related(&self) -> &[RelatedInfo] {
        &self.related
    }

    #[must_use]
    pub fn docs(&self) -> &[String] {
        &self.docs
    }

    #[must_use]
    pub fn trace_id(&self) -> Option<&str> {
        self.trace_id.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::Diagnostic;
    use crate::{ByteSpan, Severity, Stage};

    #[test]
    fn validates_regular_and_internal_diagnostics() {
        let span = ByteSpan::try_new(0, 3).expect("valid span");
        let valid = Diagnostic::try_new("E0001", Severity::Error, Stage::Parser, "bad token")
            .expect("valid id")
            .with_span(span)
            .with_help("remove token");
        assert!(valid.validate().is_ok());
        let missing_span =
            Diagnostic::try_new("E0001", Severity::Error, Stage::Parser, "x").expect("valid id");
        assert!(missing_span.validate().is_err());
        let internal = Diagnostic::try_new("E9999", Severity::Error, Stage::Internal, "boom")
            .expect("valid id");
        assert!(internal.validate().is_err());
        assert!(internal.with_trace_id("trace-1").validate().is_ok());
    }

    #[test]
    fn orders_by_file_span_id() {
        let span = ByteSpan::try_new(4, 8).expect("valid span");
        let first = Diagnostic::try_new("E0002", Severity::Warning, Stage::Lexer, "b")
            .expect("valid id")
            .with_file("a.b+")
            .with_span(span);
        let second = Diagnostic::try_new("E0001", Severity::Warning, Stage::Lexer, "a")
            .expect("valid id")
            .with_file("a.b+")
            .with_span(span);
        assert_eq!(
            first
                .cmp_deterministic(&second)
                .cmp(&std::cmp::Ordering::Greater),
            std::cmp::Ordering::Equal
        );
    }
}
