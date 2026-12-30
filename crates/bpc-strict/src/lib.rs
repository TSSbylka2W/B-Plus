#![forbid(unsafe_code)]

mod checker;
mod error;
mod literal;
mod plan_graph;

#[cfg(test)]
mod strict_security_helpers;

pub use checker::{
    StrictAnalysis, StrictCache, StrictCacheEntry, StrictCacheOutcome, check_hard_style,
    check_hard_style_syntax, check_hard_style_syntax_with_source, check_hard_style_with_source,
    check_strict, check_strict_with_analysis, check_strict_with_cache,
};
pub use error::StrictError;
pub use plan_graph::{PlanGraph, PlanState, PlanTransition, build_plan_graph};

#[cfg(test)]
mod strict_arena_tests;
#[cfg(test)]
mod strict_bits_tests;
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
mod strict_ergonomics_tests;
#[cfg(test)]
mod strict_escape_tests;
#[cfg(test)]
mod strict_extended_tests;
#[cfg(test)]
mod strict_hard_style_tests;
#[cfg(test)]
mod strict_inflight_tests;
#[cfg(test)]
mod strict_lifecycle_tests;
#[cfg(test)]
mod strict_linearity_tests;
#[cfg(test)]
mod strict_lock_rank_tests;
#[cfg(test)]
mod strict_net_tests;
#[cfg(test)]
mod strict_network_tests;
#[cfg(test)]
mod strict_plan_tests;
#[cfg(test)]
mod strict_range_tests;
#[cfg(test)]
mod strict_relational_tests;
#[cfg(test)]
mod strict_rule_tests;
#[cfg(test)]
mod strict_secret_tests;
#[cfg(test)]
mod strict_security_tests;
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
#[cfg(test)]
mod strict_unified_tests;
