#![forbid(unsafe_code)]

mod checked;
mod checker;
mod error;
mod layout;
mod ty;

pub use checked::CheckedProgram;
pub use checker::check_program;
pub use error::TypeCheckError;
pub use layout::{FieldLayout, LayoutEngine, StructLayout};
pub use ty::{IntKind, Ty};

#[cfg(test)]
mod gpu_layout_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod typecheck_tests;
