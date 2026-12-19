#![forbid(unsafe_code)]

mod checker;
mod error;
mod literal;

pub use checker::{StrictAnalysis, check_strict, check_strict_with_analysis};
pub use error::StrictError;

#[cfg(test)]
mod strict_arena_tests;
#[cfg(test)]
mod strict_capability_tests;
#[cfg(test)]
mod strict_closure_tests;
#[cfg(test)]
mod strict_const_arith_tests;
#[cfg(test)]
mod strict_const_generic_tests;
#[cfg(test)]
mod strict_enum_tests;
#[cfg(test)]
mod strict_extended_tests;
#[cfg(test)]
mod strict_linearity_tests;
#[cfg(test)]
mod strict_net_tests;
#[cfg(test)]
mod strict_range_tests;
#[cfg(test)]
mod strict_relational_tests;
#[cfg(test)]
mod strict_rule_tests;
#[cfg(test)]
mod strict_secret_tests;
#[cfg(test)]
mod strict_stage3_tests;
#[cfg(test)]
mod strict_stage9_tests;
#[cfg(test)]
mod strict_tests;
#[cfg(test)]
mod strict_thread_scope_tests;
#[cfg(test)]
mod strict_total_tests;
#[cfg(test)]
mod strict_trait_tests;
