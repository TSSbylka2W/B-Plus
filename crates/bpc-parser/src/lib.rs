#![forbid(unsafe_code)]

mod arena;
pub mod ast;
mod closures;
mod closures_scan;
mod comptime;
mod comptime_eval;
mod comptime_ops;
mod defer;
mod derive;
mod module_loader;
mod mono;
mod mono_expr;
mod mono_names;
mod mono_walk;
mod parser;
pub mod parser_entry;
mod qualifiers;
mod qualifiers_types;
mod raii;
mod raii_escape;
mod raii_expr;
mod raii_lock;
mod raii_nested;
mod span_shift;
mod traits;
mod try_desugar;
mod try_expr;
mod try_lower;

pub use module_loader::{load_program, load_program_with_tests};
pub use parser_entry::{ParseError, parse_program};
pub use qualifiers_types::{
    QualifierFlags, alignment_of, flags_of as qualifier_flags, strip as strip_qualifiers,
};

#[cfg(test)]
mod closures_tests;
#[cfg(test)]
mod derive_tests;
#[cfg(test)]
mod effects_tests;
#[cfg(test)]
mod ergonomics_tests;
#[cfg(test)]
mod module_loader_tests;
#[cfg(test)]
mod parser_extended_tests;
#[cfg(test)]
mod parser_tests;
#[cfg(test)]
mod pipe_tests;
#[cfg(test)]
mod range_bound_tests;
