#![forbid(unsafe_code)]

mod checker;
mod error;
mod literal;

pub use checker::check_strict;
pub use error::StrictError;

#[cfg(test)]
mod strict_capability_tests;
#[cfg(test)]
mod strict_linearity_tests;
#[cfg(test)]
mod strict_net_tests;
#[cfg(test)]
mod strict_rule_tests;
#[cfg(test)]
mod strict_secret_tests;
#[cfg(test)]
mod strict_tests;
#[cfg(test)]
mod strict_thread_scope_tests;
#[cfg(test)]
mod strict_total_tests;
