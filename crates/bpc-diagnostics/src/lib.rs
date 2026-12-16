#![forbid(unsafe_code)]

pub mod apply;
pub mod diagnostic;
pub mod edit;
pub mod fix;
pub mod json;
mod json_escape;
pub mod render;
pub mod severity;
pub mod span;
pub mod stage;

pub use apply::{ApplyError, apply_edits};
pub use diagnostic::{Diagnostic, DiagnosticError, RelatedInfo};
pub use edit::{Edit, EditError};
pub use fix::{Fix, FixError, FixSafety};
pub use json::to_json_line;
pub use render::{render_human, render_json_lines};
pub use severity::Severity;
pub use span::{ByteSpan, SourceSpan, SpanError};
pub use stage::Stage;

#[cfg(test)]
mod diagnostic_tests;
