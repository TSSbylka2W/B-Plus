#![forbid(unsafe_code)]

mod aligned_potentials;
mod aligned_weights;
pub mod bpe_encode;
pub mod braid;
pub mod brain_model;
mod brain_model_io;
mod brain_model_logits;
pub mod brain_ask;
pub mod brain_ask_ops;
pub mod brain_header;
pub mod brain_payload;
pub mod calibration;
mod checksum;
pub mod compiler_axes;
mod decoder_guard;
mod legacy_model;
pub mod lsh_embed7d;
pub mod native_ask;
pub mod native_model;
pub mod refractory_7d;
pub mod corpus;
pub mod corpus_code;
pub mod corpus_gen;
pub mod decoder;
pub mod phase1;
pub mod project_dag;
mod project_dag_build;
mod phase1_types;
pub mod phase2;
mod phase2_tasks;
mod phase2_types;
mod phase2_evolve;
mod phase2_evolve_cycle;
mod phase2_evolve_reinforce;
mod phase2_select;
mod phase2_evolve_seeds;
mod phase2_evolve_verify;
mod formula_mutate;
mod brain_model_slice;
mod spiking_attention_row;
mod bottom_up;
mod bottom_up_parse;
mod batch_width;
mod bottom_up_micro;
mod bottom_up_pipeline;
mod bottom_up_plan;
mod bottom_up_probe;
mod bottom_up_sigs;
mod bottom_up_steps;
mod neuro_agent_filter;
mod vault_l6;
mod decoder_mask;
pub mod dispatch;
pub mod domain_prune;
pub mod dual;
pub mod galois256;
mod gpu_brain;
mod gpu_brain_store;
pub mod gpu_snn;
mod gpu_snn_cpu;
mod gpu_snn_io;
pub mod gpu_snn_types;
pub mod gpu_token_logits;
pub mod model_prune;
pub mod neuro_agent;
pub mod neuro_agent_calculator;
mod neuro_agent_codegen;
mod neuro_agent_codegen_bplus;
mod neuro_agent_codegen_common;
mod neuro_agent_codegen_main;
mod neuro_agent_codegen_rust;
mod neuro_agent_finish;
pub mod neuro_agent_edit;
pub mod neuro_agent_gen;
mod neuro_agent_ir_codegen;
mod neuro_agent_ir_match;
mod neuro_agent_ir_parse;
mod neuro_agent_ir_plan;
mod neuro_agent_ir_rules;
mod neuro_agent_ir_synth;
mod neuro_agent_ir_synth_rules;
mod neuro_agent_ir_synth_table;
mod neuro_agent_ir_validate;
mod neuro_agent_prepare;
pub mod neuro_agent_opt;
pub mod neuro_agent_opt_laws;
pub mod neuro_agent_ir;
mod neuro_agent_label;
mod neuro_agent_numbers;
pub mod neuro_agent_plan;
mod neuro_agent_plan_bounds;
mod neuro_agent_plan_intent;
mod neuro_agent_plan_outputs;
mod neuro_agent_plan_parts;
mod neuro_agent_oracle_flow;
mod neuro_agent_plan_text;
mod neuro_agent_plan_types;
mod neuro_agent_react;
mod neuro_agent_react_util;
mod neuro_agent_refine;
pub mod neuro_agent_semantic;
pub mod neuro_agent_critic;
mod neuro_agent_semantic_intent;
mod neuro_agent_semantic_util;
pub mod neuro_agent_snn;
mod parallel_axis;
pub mod parallel_brain;
mod parallel_stdp;
pub mod polyhedral;
mod polyhedral_tile;
pub mod seeds;
pub mod snn_core;
pub mod snn_io;
pub mod snn_trainer;
pub mod snn_trainer_gpu;
mod snn_trainer_types;
pub mod sparse_tile;
pub mod spike7d;
pub mod spiking_attention;
mod spiking_attention_cpu;
mod spike7d_hash;
pub mod stdp;
pub mod synapse_batch;
pub mod terminal_corpus;
mod terminal_coverage;
pub mod ternary;
pub mod code_tokenizer;
mod code_tokenizer_norm;
mod code_tokenizer_atoms;
mod code_tokenizer_io;
pub mod tokenizer;
pub mod trainer;
pub mod transplant;
pub mod tropical;
pub mod vocab_filter;
pub mod vocab_tokens;
pub mod vault_bridge;
mod vault_bridge_extra;
mod vault_bridge_opt;
pub mod verify_bplus;
mod verify_bplus_oracle;
mod verify_pool_types;
mod verify_progress;
pub mod verify_pool;
mod sandbox_tmp;
mod verify_rust;
mod verify_rust_cargo;
mod verify_rust_oracle;
mod verify_rust_quality;
mod rust_oracle_json;
mod oracle_test_output;
mod oracle_tests;
mod oracle_bplus_assert;
mod oracle_bplus_tests;
mod oracle_quality;
mod iron_oracle;
mod compiler_repair;
#[cfg(test)]
mod oracle_verify_tests;
mod typed_synth;

pub const NEURAL_ENTITY_NAME: &str = "Anastasia";

use std::fmt::{Display, Formatter};

#[derive(Debug)]
pub enum NeuroError {
    Io(String),
    Format(String),
    Model(String),
}

impl Display for NeuroError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(message) | Self::Format(message) | Self::Model(message) => {
                write!(formatter, "{message}")
            }
        }
    }
}

impl std::error::Error for NeuroError {}

impl From<std::io::Error> for NeuroError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

pub type Result<T> = std::result::Result<T, NeuroError>;

pub fn usize_to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

pub fn usize_to_u64(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

pub fn u32_to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn alignment_and_model_size() {
        assert!(std::mem::align_of::<crate::spike7d::SpikeState7D>() >= 64);
        let model = crate::snn_core::SnnCore::new();
        let synapses = model.synapse_count();
        assert!(synapses >= 9_000_000);
        assert!(synapses <= 11_000_000);
        assert_eq!(model.layers.len(), 5);
    }
}
