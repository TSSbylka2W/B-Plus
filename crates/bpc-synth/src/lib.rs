#![forbid(unsafe_code)]

mod ast;
mod axiom_db;
mod deduce;
mod deduce_search;
mod egraph;
mod egraph_extract;
mod egraph_node;
mod egraph_rules;
mod proof;
mod render;
mod rewrite;
mod rewrite_splice;
mod unify;
mod verify;
mod walk;

pub use ast::{parse_expr_text, render_expr};
pub use axiom_db::{Axiom, AxiomDb, AxiomParam};
pub use deduce::{Deduction, DeductionStep, deduce, deduce_call};
pub use egraph::{EGraph, optimize_expr};
pub use egraph_node::Algebra;
pub use rewrite::substitute_source_call_site;
pub use verify::{verify_deduction, verify_program_text};
pub use walk::substitute_call_site;

use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SynthError {
    message: String,
}

impl SynthError {
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for SynthError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.message)
    }
}

impl std::error::Error for SynthError {}

#[cfg(test)]
mod synth_tests;
