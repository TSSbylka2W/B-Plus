#![forbid(unsafe_code)]

mod plan;
mod rng;
mod spec;

pub use plan::{ProviderCatalog, ProviderPlan};
pub use rng::FixedRng;
pub use spec::{ProviderSpec, Service};

#[cfg(test)]
mod tests;
