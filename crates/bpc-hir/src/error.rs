use bpc_diagnostics::Diagnostic;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirError {
    diagnostics: Vec<Diagnostic>,
}

impl HirError {
    pub(crate) const fn new(diagnostics: Vec<Diagnostic>) -> Self {
        Self { diagnostics }
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    pub fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl fmt::Display for HirError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "HIR lowering failed with {} diagnostic(s)",
            self.diagnostics.len()
        )
    }
}

impl std::error::Error for HirError {}
