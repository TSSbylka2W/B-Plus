#![forbid(unsafe_code)]

mod checked;
mod checker;
mod const_eval;
mod error;
mod layout;
mod qualifiers;
mod ty;
mod vector_element;
mod vector_ty;

pub use checked::CheckedProgram;
pub use checker::check_program;
pub use error::TypeCheckError;
pub use layout::{FieldLayout, LayoutEngine, StructLayout};
pub use ty::{IntKind, Ty};
pub use vector_element::VectorElement;
pub use vector_ty::{builtin_type, vector_type};

#[cfg(test)]
mod compile_error_tests;
#[cfg(test)]
mod gpu_layout_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod typecheck_borrow_tests;
#[cfg(test)]
mod typecheck_tests;
#[cfg(test)]
mod typecheck_view_tests;
#[cfg(test)]
mod vector_tests;
