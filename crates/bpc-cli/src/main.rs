#![forbid(unsafe_code)]

mod args;
mod args_extra;
mod commands;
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
mod graph;
mod hlsl;
mod hlsl_gpu;
mod hlsl_util;
mod hybrid;
mod native;
mod pipeline;
mod render;
mod tester;

#[cfg(test)]
mod args_tests;
#[cfg(test)]
mod bce_tests;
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
