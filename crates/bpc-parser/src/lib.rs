#![forbid(unsafe_code)]

pub mod ast;
mod module_loader;
mod parser;
pub mod parser_entry;

pub use module_loader::load_program;
pub use parser_entry::{ParseError, parse_program};

#[cfg(test)]
mod module_loader_tests;
#[cfg(test)]
mod parser_tests;
