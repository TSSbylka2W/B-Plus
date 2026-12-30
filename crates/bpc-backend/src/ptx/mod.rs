pub mod emit_arith;
pub mod types;
pub mod uni;
pub mod uni_builtin;
pub mod uni_call;
pub mod uni_cast;
pub mod uni_const;
pub mod uni_instr;
pub mod uni_mem;
pub mod uni_mem2;
pub mod uni_ops;
pub mod uni_prep;
pub mod uni_simd;
pub mod uni_simd_query;
pub mod uni_simd_sat;
pub mod uni_simd_vec;
pub mod uni_vec;
pub mod uni_warp;

use crate::error::BackendError;
use bpc_mir::MirProgram;
use std::fmt::Write;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PtxOptions {
    pub sm: String,
}

impl Default for PtxOptions {
    fn default() -> Self {
        Self {
            sm: "sm_120".to_owned(),
        }
    }
}

impl PtxOptions {
    pub fn with_sm(sm: &str) -> Result<Self, BackendError> {
        Ok(Self {
            sm: normalize_sm(sm)?,
        })
    }

    pub fn target(&self) -> Result<String, BackendError> {
        normalize_sm(&self.sm)
    }
}

fn normalize_sm(sm: &str) -> Result<String, BackendError> {
    let trimmed = sm.trim();
    let digits = trimmed.strip_prefix("sm_").unwrap_or(trimmed);
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(BackendError::new(format!(
            "invalid PTX target `{sm}` (expected sm_<arch> such as sm_120)"
        )));
    }
    Ok(format!("sm_{digits}"))
}

pub fn generate(program: &MirProgram, options: &PtxOptions) -> Result<String, BackendError> {
    let target = options.target()?;
    let kernels: Vec<&bpc_mir::MirFunction> = program
        .functions
        .iter()
        .filter(|function| function.neuro_flags.gpu())
        .collect();
    if kernels.is_empty() {
        return Err(BackendError::new(
            "no #[gpu] functions found for PTX generation",
        ));
    }
    let mut output = header_with(&target, "8.8");
    for function in kernels {
        let text = uni::emit_function(program, function)?;
        output.push_str(&text);
        if !output.ends_with('\n') {
            output.push('\n');
        }
        output.push('\n');
    }
    Ok(output)
}

fn header_with(target: &str, version: &str) -> String {
    let mut output = String::new();
    let _ = writeln!(output, ".version {version}");
    let _ = writeln!(output, ".target {target}");
    output.push_str(".address_size 64\n\n");
    output
}

#[cfg(test)]
pub mod tests;
