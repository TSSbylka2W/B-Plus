#![forbid(unsafe_code)]

mod campaign;
mod clobber;
mod engines;
mod generator;
mod lower;
mod shrinker;

pub use campaign::{
    CampaignConfig, DEFAULT_MAX_SHRINK_LINES, DEFAULT_PROGRAMS, DifferentialReport, Mismatch,
    run_campaign, verify_source,
};
pub use clobber::apply_clobber_report;
pub use engines::{
    EngineInfo, EngineResult, engine_info, normalize_output, run_gpu, run_llvm, run_native, run_vm,
};
pub use generator::{BOUNDARY_CONSTANTS, GeneratedProgram, Rng, generate, mutate};
pub use lower::{lower_source, summarize_diagnostics};
pub use shrinker::{line_count, shrink};
