#![forbid(unsafe_code)]

mod checker;
mod error;
mod literal;

pub use checker::check_strict;
pub use error::StrictError;

#[cfg(test)]
mod strict_tests;
