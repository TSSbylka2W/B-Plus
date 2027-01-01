#![forbid(unsafe_code)]

mod args;
mod args_compile;
mod args_extra;
mod args_free;
mod args_neuro;
mod args_neuro_serve;
mod args_synth;
mod args_vault;
mod bake;
mod check_cache;
mod check_cache_canonical;
mod check_cache_canonical_expr;
mod check_cache_canonical_item;
mod check_cache_canonical_refs;
mod check_cache_canonical_stmt;
mod check_cache_canonical_type;
mod check_cache_sha256;
mod check_cache_store;
mod commands;
mod compile;
mod debug_cmd;
mod diag_log;
mod doctor;
mod dump;
mod error;
mod explain;
mod explain_catalog;
mod explain_layout;
mod explain_middle;
mod explain_strict;
mod explain_strict_ext;
mod fixer;
mod formatter;
mod gpu_cmd;
mod gpu_exec;
mod graph;
mod graph_html;
mod graph_pipeline;
mod graph_plan;
mod graph_svg;
mod graph_svg_pipe;
mod graph_svg_plan;
mod hlsl;
mod hlsl_gpu;
mod hlsl_util;
mod hybrid;
mod hybrid_consts;
mod hybrid_host;
mod hybrid_kernel;
mod hybrid_kernel_remap;
mod hybrid_lower;
mod hybrid_shape;
mod init;
mod llms;
mod mcp;
mod mcp_debug;
mod mcp_json;
mod mcp_neuro;
mod modernize;
mod modernize_canonical;
mod native;
mod neuro_agent;
mod neuro_chat;
mod neuro_cmd;
mod neuro_code_agent;
mod neuro_code_agent_patch;
mod neuro_corpus;
mod neuro_distill;
mod neuro_http;
mod neuro_json;
mod neuro_live;
mod neuro_migrate;
mod neuro_opt_twist;
mod neuro_phase1;
mod neuro_phase2;
mod neuro_pretrain;
mod neuro_proxy;
mod neuro_read;
mod neuro_serve;
mod neuro_serve_model;
mod neuro_sft;
mod neuro_surgery;
mod neuro_train;
mod neuro_wake;
mod pipeline;
mod pipeline_policy;
mod render;
mod synth;
mod tester;
mod tooling_cmd;
mod verify;

#[cfg(test)]
mod args_tests;
#[cfg(test)]
mod bce_tests;
#[cfg(test)]
mod check_cache_tests;
#[cfg(test)]
mod diag_log_tests;
#[cfg(test)]
mod explain_tests;
#[cfg(test)]
mod fixer_tests;
#[cfg(test)]
mod formatter_tests;
#[cfg(test)]
mod hlsl_tests;
#[cfg(test)]
mod neuro_code_agent_tests;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match commands::dispatch(args.clone()) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            render::report(&error);
            diag_log::record(&error, &args);
            ExitCode::FAILURE
        }
    }
}
