use bpc_diagnostics::Diagnostic;

#[derive(Debug)]
pub enum CliError {
    Usage(String),
    Io(String),
    Runtime(String),
    Diagnostics(Vec<Diagnostic>),
}

impl CliError {
    pub fn usage(message: impl Into<String>) -> Self {
        Self::Usage(message.into())
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::Io(message.into())
    }
}
