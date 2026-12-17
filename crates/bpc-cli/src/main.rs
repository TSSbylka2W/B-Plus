#![forbid(unsafe_code)]

mod args;
mod commands;
mod doctor;
mod dump;
mod error;
mod explain;
mod explain_catalog;
mod explain_layout;
mod explain_middle;
mod explain_strict;
mod fixer;
mod formatter;
mod graph;
mod hlsl;
mod hlsl_gpu;
mod hlsl_util;
mod native;
mod pipeline;
mod render;
mod tester;

#[cfg(test)]
mod args_tests;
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
    match commands::dispatch(std::env::args().skip(1)) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            render::report(&error);
            ExitCode::FAILURE
        }
    }
}
