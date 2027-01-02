#![forbid(unsafe_code)]
#![allow(dead_code)]

pub mod active_inference;
pub mod admissibility;
pub mod admissibility_priority;
pub mod agency;
mod aligned_potentials;
mod aligned_weights;
pub mod ask_bridge;
mod ask_context;
pub mod ask_session;
pub mod auto_train;
pub mod batch_width;
pub(crate) mod blockwise_synth;
mod bottom_up;
mod bottom_up_branch;
mod bottom_up_micro;
mod bottom_up_parse;
mod bottom_up_pipeline;
mod bottom_up_plan;
mod bottom_up_probe;
mod bottom_up_sigs;
mod bottom_up_steps;
pub mod boundary;
pub mod bpe_encode;
pub mod bplus_primitives;
pub mod braid;
pub mod brain_ask;
pub mod brain_ask_ops;
pub mod brain_distill;
pub(crate) mod brain_distill_eval;
pub(crate) mod brain_distill_ops;
pub mod brain_header;
pub mod brain_model;
mod brain_model_io;
mod brain_model_logits;
mod brain_model_slice;
pub mod brain_payload;
pub mod calibration;
mod cegis_bplus_mutate;
mod checksum;
pub mod compiler_axes;
pub mod corpus;
pub mod corpus_code;
pub mod corpus_gen;
pub mod curriculum;
pub mod curriculum_frontier;
pub mod daypart;
mod deception_loop;
pub mod decoder;
pub mod decoder_guard;
mod decoder_mask;
pub mod decoder_style;
pub mod deliberation;
mod dialogue_plans;
pub mod digital_identity;
pub mod dispatch;
pub mod distill_data;
pub mod dmn;
mod dmn_contradiction;
pub mod domain_prune;
pub mod dual;
pub mod embodiment;
pub mod fim_data;
mod formula_mutate;
pub mod galois256;
pub mod geodesic;
pub mod golden;
mod gpu_brain;
mod gpu_brain_store;
pub(crate) mod gpu_opt_dispatch;
pub mod gpu_opt_harness;
pub mod gpu_opt_hemisphere;
#[cfg(test)]
#[path = "gpu_opt_tests.rs"]
mod gpu_opt_tests;
pub(crate) mod gpu_opt_timer;
pub mod gpu_opt_train;
pub mod gpu_opt_weights;
pub mod gpu_resident;
pub mod gpu_snn;
mod gpu_snn_cpu;
mod gpu_snn_io;
pub mod gpu_snn_types;
pub mod gpu_token_logits;
pub mod greeting_contact;
pub mod grpo;
mod grpo_batch;
mod grpo_rollout;
pub mod hard_exam;
pub mod homeostasis;
pub mod imagination;
pub mod inbound_audit;
pub mod instance_mortality;
pub mod intent;
pub mod itl_rstdp;
mod legacy_model;
pub mod liquid_time;
pub mod live;
mod live_bridge;
mod live_care;
mod live_repo;
pub mod live_voice;
pub mod lobe_engineering;
pub mod lobes;
pub mod logical_license;
pub mod lsh_embed7d;
pub mod meta_observer;
mod meta_store;
mod meta_types;
pub mod mind_systems;
pub mod model_prune;
pub mod native_ask;
mod native_ask_generate;
pub mod native_model;
pub mod native_sft;
mod native_sft_planes;
pub mod neuro_agent;
pub mod neuro_agent_calculator;
mod neuro_agent_codegen;
mod neuro_agent_codegen_bplus;
mod neuro_agent_codegen_common;
mod neuro_agent_codegen_main;
mod neuro_agent_codegen_rust;
mod neuro_agent_codegen_score;
pub mod neuro_agent_edit;
mod neuro_agent_filter;
mod neuro_agent_finish;
pub mod neuro_agent_gen;
mod neuro_agent_ir_codegen;
mod neuro_agent_ir_codegen_collection;
mod neuro_agent_ir_codegen_globals;
mod neuro_agent_ir_codegen_magic;
mod neuro_agent_ir_dataflow;
mod neuro_agent_ir_helpers;
mod neuro_agent_ir_match;
mod neuro_agent_ir_parse;
mod neuro_agent_ir_plan;
mod neuro_agent_ir_program;
mod neuro_agent_ir_program_call;
mod neuro_agent_ir_program_collection;
mod neuro_agent_ir_program_modular;
mod neuro_agent_ir_program_ring;
mod neuro_agent_ir_program_swar;
mod neuro_agent_ir_program_util;
mod neuro_agent_ir_rules;
mod neuro_agent_ir_synth;
mod neuro_agent_ir_synth_piece;
mod neuro_agent_ir_synth_rules;
mod neuro_agent_ir_synth_table;
mod neuro_agent_ir_validate;
mod neuro_agent_prefill;
mod neuro_agent_prepare;
pub mod neuro_agent_prompt;
mod neuro_agent_rust_shaping;
mod neuro_agent_signature;
pub mod neuromod;
mod neuromod_deception;
mod neuromod_inertia;
mod neuromod_relational;
pub mod neuromodulation;
pub mod online_distill;
mod online_distill_replay;
pub use online_distill_replay::distill_tokens_batch_weighted_cached;
pub mod opt_twist;
pub(crate) mod opt_twist_actions;
pub(crate) mod opt_twist_cache;
pub(crate) mod opt_twist_cost;
pub(crate) mod opt_twist_curriculum;
pub(crate) mod opt_twist_cycle;
pub(crate) mod opt_twist_daemon;
pub(crate) mod opt_twist_eval;
pub(crate) mod opt_twist_features;
pub(crate) mod opt_twist_graph;
pub(crate) mod opt_twist_hard_cases;
pub(crate) mod opt_twist_hemisphere;
pub(crate) mod opt_twist_learn;
pub(crate) mod opt_twist_llvm;
pub(crate) mod opt_twist_log;
pub(crate) mod opt_twist_native;
pub(crate) mod opt_twist_policy;
pub(crate) mod opt_twist_replay;
pub(crate) mod opt_twist_scope;
pub(crate) mod opt_twist_synth;
pub(crate) mod opt_twist_weights;
pub mod phase1;
mod phase1_types;
pub mod phase2;
mod phase2_evolve;
mod phase2_evolve_cycle;
mod phase2_evolve_reinforce;
mod phase2_evolve_seeds;
mod phase2_evolve_verify;
pub mod phase2_primitives;
mod phase2_random;
mod phase2_select;
mod phase2_tasks;
mod phase2_types;
pub mod phenomenal;
pub mod predictive;
pub mod pretrain;
pub mod priming;
pub mod proactive_care;
pub mod project_dag;
mod project_dag_build;
mod project_dag_crate;
mod project_dag_signature;
pub mod refractory_7d;
pub mod repo_synth;
mod repo_synth_context;
mod repo_synth_verify;
mod repo_workspace;
pub mod resilient_bond;
pub mod resonance;
pub mod safety_guard;
pub mod self_evolve;
mod semantic_deception;
pub mod semantic_topology;
pub mod senses;
mod senses_scan;
mod senses_tempo;
mod sft_confrontation;
mod sft_contract;
pub mod sft_dataset;
pub mod sft_decoder;
mod sft_decoder_features;
pub mod sft_decoder_grow;
mod sft_decoder_infer;
mod sft_decoder_io;
mod sft_decoder_math;
mod sft_decoder_opt;
mod sft_decoder_seq;
mod sft_decoder_seq_bwd;
mod sft_decoder_train;
mod sft_everyday;
mod sft_playful;
mod sft_sampler;
mod sft_scenarios;
mod sft_warm_affection;
pub mod sheaf_plan;
pub mod social_note;
pub mod somatic;
pub mod speech_policy;
pub mod spike_bus;
pub mod spike_runtime;
mod spike_runtime_worker;
mod spiking_attention_row;
pub mod state_conditioning;
pub mod state_tensor;
pub mod std_idiom_examples;
pub mod teleology;
pub mod theory_of_mind;
pub mod thinking_loop;
mod trajectory;
mod trajectory_base64;
mod trajectory_binary;
mod trajectory_codec;
mod trajectory_compact;
mod trajectory_distortion;
mod trajectory_presence;
mod trajectory_relational_codec;
pub mod truth_audit;
mod vault_l6;
pub mod watchdog;
pub mod weak_class_cycle;
pub mod workspace;
mod workspace_care;
mod workspace_cognition;
mod workspace_loop;
mod workspace_loop_util;
mod workspace_plan;
mod workspace_probe;
mod workspace_relational;
mod workspace_relational_admissibility;
mod workspace_relational_after;
mod workspace_relational_guard;
mod workspace_relational_util;
mod workspace_status;
mod workspace_tick;
mod workspace_tick_complete;
mod workspace_tick_consciousness;
mod workspace_tick_frame;
mod workspace_tick_plans;
mod workspace_tick_stage;
mod workspace_tick_util;
pub mod world_model;
pub use neuro_agent_prefill::prefill_round;
mod cegis_bplus;
mod cegis_bplus_asserts;
mod cegis_rust;
mod neuro_agent_cegis;
mod neuro_agent_cegis_expr;
mod neuro_agent_cegis_if;
mod neuro_agent_cegis_literal;
mod neuro_agent_cegis_verify;
mod neuro_agent_constraints;
mod neuro_agent_constraints_dp;
mod neuro_agent_constraints_graph;
mod neuro_agent_constraints_ir;
mod neuro_agent_constraints_parse;
mod neuro_agent_constraints_primitives;
mod neuro_agent_constraints_struct;
mod neuro_agent_elite;
pub mod neuro_agent_ir;
mod neuro_agent_label;
mod neuro_agent_numbers;
pub mod neuro_agent_opt;
pub mod neuro_agent_opt_laws;
mod neuro_agent_oracle_flow;
mod neuro_agent_origin;
pub mod neuro_agent_plan;
mod neuro_agent_plan_bounds;
mod neuro_agent_plan_intent;
mod neuro_agent_plan_outputs;
mod neuro_agent_plan_parts;
mod neuro_agent_plan_text;
mod neuro_agent_plan_types;
mod neuro_agent_react;
mod neuro_agent_react_reward;
mod neuro_agent_react_setup;
mod neuro_agent_react_state;
mod neuro_agent_react_util;
mod neuro_agent_setup_cache;
pub use neuro_agent_origin::enforce_nn_only;
pub mod code_tokenizer;
mod code_tokenizer_atoms;
mod code_tokenizer_io;
mod code_tokenizer_norm;
mod compiler_repair;
mod iron_oracle;
pub mod neuro_agent_critic;
mod neuro_agent_refine;
pub mod neuro_agent_semantic;
mod neuro_agent_semantic_intent;
mod neuro_agent_semantic_util;
pub mod neuro_agent_snn;
mod neuro_agent_snn_events;
mod oracle_bplus_assert;
mod oracle_bplus_tests;
mod oracle_callsite;
mod oracle_quality;
mod oracle_test_output;
mod oracle_tests;
#[cfg(test)]
mod oracle_verify_tests;
mod parallel_axis;
pub mod parallel_brain;
mod parallel_stdp;
pub mod polyhedral;
mod polyhedral_tile;
mod rust_oracle_json;
#[cfg(test)]
mod rust_render_tests;
#[cfg(test)]
mod safety_tests;
mod sandbox_tmp;
pub mod seeds;
pub mod snn_core;
pub mod snn_io;
pub mod snn_trainer;
pub mod snn_trainer_gpu;
mod snn_trainer_types;
pub mod sparse_tile;
pub mod spike7d;
mod spike7d_hash;
pub mod spiking_attention;
mod spiking_attention_cpu;
pub mod stdp;
pub mod synapse_batch;
pub mod terminal_corpus;
mod terminal_coverage;
pub mod ternary;
pub mod tokenizer;
pub mod trainer;
pub mod transplant;
pub mod tropical;
mod typed_synth;
pub mod vault_bridge;
mod vault_bridge_extra;
mod vault_bridge_opt;
pub mod verify_bplus;
mod verify_bplus_oracle;
pub mod verify_pool;
mod verify_pool_types;
mod verify_progress;
mod verify_rust;
mod verify_rust_cargo;
mod verify_rust_oracle;
mod verify_rust_quality;
pub mod vocab_filter;
pub mod vocab_tokens;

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

pub fn configure_compute_threads() {
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(12)
        .build_global();
}

#[cfg(test)]
#[path = "ask_context_tests.rs"]
mod ask_context_tests;
#[cfg(test)]
#[path = "bpe_encode_tests.rs"]
mod bpe_encode_tests;
#[cfg(test)]
#[path = "greeting_omission_tests.rs"]
mod greeting_omission_tests;
#[cfg(test)]
#[path = "inbound_audit_tests.rs"]
mod inbound_audit_tests;
#[cfg(test)]
#[path = "mind_agency_tests.rs"]
mod mind_agency_tests;
#[cfg(test)]
#[path = "mind_deception_tests.rs"]
mod mind_deception_tests;
#[cfg(test)]
#[path = "mind_geodesic_tests.rs"]
mod mind_geodesic_tests;
#[cfg(test)]
#[path = "mind_life_tests.rs"]
mod mind_life_tests;
#[cfg(test)]
#[path = "mind_tests.rs"]
mod mind_tests;
#[cfg(test)]
#[path = "pretrain_tests.rs"]
mod pretrain_tests;
#[cfg(test)]
#[path = "relational_bond_tests.rs"]
mod relational_bond_tests;
#[cfg(test)]
#[path = "relational_tests.rs"]
mod relational_tests;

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
