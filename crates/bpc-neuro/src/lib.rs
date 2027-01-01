#![forbid(unsafe_code)]
#![allow(dead_code)]

pub mod admissibility;
pub mod admissibility_priority;
pub mod agency;
pub mod digital_identity;
pub mod homeostasis;
pub mod instance_mortality;
pub mod phenomenal;
pub mod teleology;
pub mod world_model;
pub mod lobe_engineering;
pub mod opt_twist;
pub(crate) mod opt_twist_actions;
pub(crate) mod opt_twist_cache;
pub(crate) mod opt_twist_cost;
pub(crate) mod opt_twist_curriculum;
pub(crate) mod opt_twist_cycle;
pub(crate) mod opt_twist_daemon;
pub(crate) mod opt_twist_hard_cases;
pub(crate) mod opt_twist_eval;
pub(crate) mod opt_twist_features;
pub(crate) mod opt_twist_graph;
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
pub mod gpu_opt_harness;
pub mod gpu_opt_train;
pub(crate) mod gpu_opt_dispatch;
pub mod gpu_opt_hemisphere;
pub(crate) mod gpu_opt_timer;
pub mod gpu_opt_weights;
#[cfg(test)]
#[path = "gpu_opt_tests.rs"]
mod gpu_opt_tests;
pub mod lobes;
mod aligned_potentials;
pub mod ask_bridge;
mod ask_context;
pub mod ask_session;
pub mod daypart;
mod aligned_weights;
pub mod embodiment;
pub mod bpe_encode;
pub mod bplus_primitives;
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
pub mod deliberation;
pub mod decoder_guard;
pub mod decoder_style;
pub mod dmn;
mod dmn_contradiction;
mod dialogue_plans;
pub mod geodesic;
pub mod greeting_contact;
pub mod social_note;
pub mod boundary;
pub mod inbound_audit;
mod neuromod_relational;
mod neuro_agent_signature;
pub mod golden;
pub mod brain_distill;
pub(crate) mod brain_distill_eval;
pub(crate) mod brain_distill_ops;
pub mod distill_data;
pub mod active_inference;
pub mod itl_rstdp;
pub mod logical_license;
pub mod online_distill;
pub mod grpo;
pub mod fim_data;
pub mod sheaf_plan;
pub mod std_idiom_examples;
pub mod curriculum_frontier;
pub(crate) mod blockwise_synth;
pub mod imagination;
pub mod intent;
pub mod liquid_time;
pub mod live;
mod live_bridge;
mod live_care;
pub mod live_voice;
pub mod meta_observer;
mod meta_store;
mod meta_types;
pub mod resonance;
mod live_repo;
pub mod neuromod;
mod neuromod_inertia;
pub mod neuromodulation;
pub mod predictive;
pub mod priming;
pub mod proactive_care;
pub mod resilient_bond;
pub mod safety_guard;
pub mod semantic_topology;
pub mod senses;
mod senses_scan;
mod senses_tempo;
pub mod sft_dataset;
mod sft_confrontation;
mod sft_contract;
mod sft_everyday;
mod sft_playful;
mod sft_scenarios;
mod sft_warm_affection;
pub mod sft_decoder;
mod sft_sampler;
mod sft_decoder_features;
pub mod sft_decoder_grow;
mod sft_decoder_opt;
mod sft_decoder_train;
mod sft_decoder_math;
mod sft_decoder_infer;
mod sft_decoder_io;
mod sft_decoder_seq;
mod sft_decoder_seq_bwd;
pub mod pretrain;
pub mod somatic;
pub mod spike_bus;
pub mod spike_runtime;
mod spike_runtime_worker;
pub mod speech_policy;
pub mod state_conditioning;
pub mod state_tensor;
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
mod workspace_tick_consciousness;
mod workspace_relational;
mod workspace_relational_admissibility;
mod workspace_relational_after;
mod workspace_relational_guard;
mod workspace_relational_util;
mod neuromod_deception;
mod semantic_deception;
mod deception_loop;
mod workspace_tick_util;
pub mod truth_audit;
pub mod workspace;
mod workspace_care;
mod workspace_cognition;
mod workspace_loop;
mod workspace_loop_util;
pub mod weak_class_cycle;
pub mod curriculum;
pub mod hard_exam;
pub mod auto_train;
mod workspace_status;
mod workspace_plan;
mod workspace_probe;
mod workspace_tick;
mod workspace_tick_complete;
mod workspace_tick_frame;
mod workspace_tick_plans;
mod workspace_tick_stage;
pub mod mind_systems;
pub mod self_evolve;
pub mod watchdog;
mod legacy_model;
pub mod lsh_embed7d;
pub mod native_ask;
mod native_ask_generate;
mod native_sft_planes;
pub mod native_model;
pub mod native_sft;
pub mod refractory_7d;
pub mod corpus;
pub mod corpus_code;
pub mod corpus_gen;
pub mod decoder;
pub mod phase1;
pub mod project_dag;
mod project_dag_build;
mod project_dag_crate;
mod project_dag_signature;
pub mod repo_synth;
mod repo_synth_context;
mod repo_synth_verify;
mod repo_workspace;
mod phase1_types;
pub mod phase2;
pub mod phase2_primitives;
mod phase2_random;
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
pub mod batch_width;
mod bottom_up_branch;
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
pub mod gpu_resident;
pub mod gpu_token_logits;
pub mod model_prune;
pub mod neuro_agent;
pub mod neuro_agent_calculator;
mod neuro_agent_codegen;
mod neuro_agent_codegen_score;
mod neuro_agent_codegen_bplus;
mod neuro_agent_codegen_common;
mod neuro_agent_codegen_main;
mod neuro_agent_codegen_rust;
mod neuro_agent_finish;
pub mod neuro_agent_edit;
pub mod neuro_agent_gen;
mod neuro_agent_ir_codegen;
mod neuro_agent_ir_codegen_collection;
mod neuro_agent_ir_codegen_globals;
mod neuro_agent_ir_codegen_magic;
mod neuro_agent_ir_match;
mod neuro_agent_ir_parse;
mod neuro_agent_ir_plan;
mod neuro_agent_ir_rules;
mod neuro_agent_ir_dataflow;
mod neuro_agent_ir_helpers;
mod neuro_agent_ir_program;
mod neuro_agent_ir_program_call;
mod neuro_agent_ir_program_collection;
mod neuro_agent_ir_program_modular;
mod neuro_agent_ir_program_ring;
mod neuro_agent_ir_program_swar;
mod neuro_agent_ir_program_util;
mod neuro_agent_ir_synth;
mod neuro_agent_ir_synth_piece;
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
mod neuro_agent_react_state;
mod neuro_agent_setup_cache;
mod neuro_agent_react_reward;
mod neuro_agent_react_util;
mod cegis_bplus;
mod cegis_bplus_asserts;
mod cegis_rust;
mod cegis_sft;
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
mod neuro_agent_origin;
pub use neuro_agent_origin::enforce_nn_only;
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
mod oracle_callsite;
mod oracle_test_output;
mod oracle_tests;
mod oracle_bplus_assert;
mod oracle_bplus_tests;
mod oracle_quality;
mod iron_oracle;
mod compiler_repair;
#[cfg(test)]
mod oracle_verify_tests;
#[cfg(test)]
mod safety_tests;
#[cfg(test)]
mod rust_render_tests;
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

pub fn configure_compute_threads() {
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(12)
        .build_global();
}

#[cfg(test)] #[path = "mind_tests.rs"] mod mind_tests;
#[cfg(test)] #[path = "mind_life_tests.rs"] mod mind_life_tests;
#[cfg(test)] #[path = "mind_geodesic_tests.rs"] mod mind_geodesic_tests;
#[cfg(test)] #[path = "mind_agency_tests.rs"] mod mind_agency_tests;
#[cfg(test)] #[path = "mind_deception_tests.rs"] mod mind_deception_tests;
#[cfg(test)] #[path = "greeting_omission_tests.rs"] mod greeting_omission_tests;
#[cfg(test)] #[path = "relational_tests.rs"] mod relational_tests;
#[cfg(test)] #[path = "inbound_audit_tests.rs"] mod inbound_audit_tests;
#[cfg(test)] #[path = "relational_bond_tests.rs"] mod relational_bond_tests;
#[cfg(test)] #[path = "ask_context_tests.rs"] mod ask_context_tests;
#[cfg(test)] #[path = "pretrain_tests.rs"] mod pretrain_tests;
#[cfg(test)] #[path = "bpe_encode_tests.rs"] mod bpe_encode_tests;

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
