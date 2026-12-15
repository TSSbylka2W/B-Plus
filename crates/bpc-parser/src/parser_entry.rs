use crate::ast::Program;
use crate::parser::Parser;
use bpc_diagnostics::Diagnostic;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParseError {
    diagnostics: Vec<Diagnostic>,
}

impl ParseError {
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    #[must_use]
    pub fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "parsing failed with {} diagnostic(s)",
            self.diagnostics.len()
        )
    }
}

impl std::error::Error for ParseError {}

pub fn parse_program(source: &str, file: &str) -> Result<Program, ParseError> {
    Parser::new(source.to_owned(), file.to_owned())
        .parse()
        .map_err(|diagnostics| ParseError { diagnostics })
}
