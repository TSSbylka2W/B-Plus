mod adamw;
mod analysis;
mod bitplane;
mod elementwise;
mod mega_fusion;
mod emit;
mod emit_arith;
mod emit_cast;
mod emit_fuse;
mod emit_mem;
mod emit_ops;
mod flow;
mod flow_bounds;
mod flow_edges;
mod flow_guard;
mod flow_loops;
mod matmul;
mod quant;
mod ranges;
mod types;
mod validate;

use crate::error::BackendError;
use bpc_mir::MirProgram;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PtxOptions {
    pub sm: String,
}

impl Default for PtxOptions {
    fn default() -> Self {
        Self { sm: "sm_120".to_owned() }
    }
}

impl PtxOptions {
    pub fn with_sm(sm: &str) -> Result<Self, BackendError> {
        Ok(Self { sm: normalize_sm(sm)? })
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
        return Err(BackendError::new("no #[gpu] functions found for PTX generation"));
    }
    let mut output = header(&target);
    for function in kernels {
        validate::validate_function(function)?;
        let kind = analysis::classify(function);
        let text = match kind {
            analysis::KernelKind::Matmul => matmul::emit(function)?,
            analysis::KernelKind::Elementwise(subkind) => elementwise::emit(function, subkind)?,
            analysis::KernelKind::Bitplane => bitplane::emit(function)?,
            analysis::KernelKind::QuantDot => quant::emit(function)?,
            analysis::KernelKind::MegaFusion => mega_fusion::emit(function)?,
            analysis::KernelKind::AdamW => adamw::emit(function)?,
            analysis::KernelKind::Generic => emit::emit_function(function)?,
        };
        output.push_str(&text);
        if !output.ends_with('\n') {
            output.push('\n');
        }
        output.push('\n');
    }
    Ok(output)
}

fn header(target: &str) -> String {
    let mut output = String::new();
    output.push_str(".version 8.5\n");
    output.push_str(&format!(".target {target}\n"));
    output.push_str(".address_size 64\n\n");
    output
}

fn single(text: String) -> String {
    let mut output = header("sm_120");
    output.push_str(&text);
    if !output.ends_with('\n') {
        output.push('\n');
    }
    output.push('\n');
    output
}

pub fn generate_adamw(function: &bpc_mir::MirFunction) -> Result<String, BackendError> {
    validate::validate_function(function)?;
    Ok(single(adamw::emit(function)?))
}

pub fn generate_fused_linear(function: &bpc_mir::MirFunction) -> Result<String, BackendError> {
    validate::validate_function(function)?;
    Ok(single(mega_fusion::emit(function)?))
}

#[cfg(test)]
mod tests;
