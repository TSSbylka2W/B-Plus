use bpc_hir::FunctionId;
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DebugLocation {
    pub function: FunctionId,
    pub block: usize,
    pub instr: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VmError {
    message: String,
    location: Option<DebugLocation>,
}

impl VmError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            location: None,
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn location(&self) -> Option<DebugLocation> {
        self.location
    }

    #[must_use]
    pub fn with_location(mut self, location: DebugLocation) -> Self {
        if self.location.is_none() {
            self.location = Some(location);
        }
        self
    }
}

impl fmt::Display for VmError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for VmError {}
