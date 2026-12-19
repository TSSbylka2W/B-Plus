use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SysError {
    operation: &'static str,
    code: i32,
}

impl SysError {
    pub const fn new(operation: &'static str, code: i32) -> Self {
        Self { operation, code }
    }

    pub const fn code(self) -> i32 {
        self.code
    }

    pub const fn operation(self) -> &'static str {
        self.operation
    }
}

impl fmt::Display for SysError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} failed with error {}",
            self.operation, self.code
        )
    }
}

impl std::error::Error for SysError {}
