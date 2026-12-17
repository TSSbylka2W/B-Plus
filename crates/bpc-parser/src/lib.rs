#![forbid(unsafe_code)]

pub mod ast;
mod defer;
mod module_loader;
mod mono;
mod mono_expr;
mod mono_names;
mod mono_walk;
mod parser;
pub mod parser_entry;
mod span_shift;

pub use module_loader::{load_program, load_program_with_tests};
pub use parser_entry::{ParseError, parse_program};

#[cfg(test)]
mod module_loader_tests;
#[cfg(test)]
mod parser_tests;
