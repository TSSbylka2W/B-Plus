#![forbid(unsafe_code)]

mod checked;
mod checker;
mod error;
mod ty;

pub use checked::CheckedProgram;
pub use checker::check_program;
pub use error::TypeCheckError;
pub use ty::{IntKind, Ty};

#[cfg(test)]
mod typecheck_tests;
