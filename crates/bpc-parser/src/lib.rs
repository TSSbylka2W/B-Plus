#![forbid(unsafe_code)]

pub mod ast;
mod parser;
pub mod parser_entry;

pub use parser_entry::{ParseError, parse_program};

#[cfg(test)]
mod parser_tests;
