#![forbid(unsafe_code)]

mod args;
mod commands;
mod doctor;
mod dump;
mod error;
mod graph;
mod native;
mod pipeline;
mod render;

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
