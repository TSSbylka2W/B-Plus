#![forbid(unsafe_code)]

mod args;
mod commands;
mod error;
mod pipeline;
mod render;

use std::process::ExitCode;

fn main() -> ExitCode {
    match commands::dispatch(std::env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            render::report(&error);
            ExitCode::FAILURE
        }
    }
}
