#![forbid(unsafe_code)]

mod builtin_params;
mod def;
mod error;
mod ids;
mod resolution;
mod resolver;
mod scope;

pub use builtin_params::builtin_parameters;
pub use def::{Def, DefKind};
pub use error::ResolveError;
pub use ids::{DefId, ScopeId};
pub use resolution::{Reference, Resolution};
pub use resolver::resolve_program;
pub use scope::{Scope, ScopeKind};

#[cfg(test)]
mod resolver_tests;
