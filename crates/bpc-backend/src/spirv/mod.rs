mod addr;
mod cfg;
mod ctx;
mod emitter;
mod generic;
mod opcodes;
mod ops;
mod setup;
mod special;
mod types;
mod validate;

use crate::error::BackendError;
use bpc_mir::{MirFunction, MirProgram};
use bpc_typecheck::{Ty, VectorElement};
use emitter::Emitter;
use opcodes::*;
use types::TypeTable;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpirvOptions {
    pub local_size: [u32; 3],
}

impl Default for SpirvOptions {
    fn default() -> Self {
        Self { local_size: [64, 1, 1] }
    }
}

impl SpirvOptions {
    pub fn new(local_size: [u32; 3]) -> Result<Self, BackendError> {
        if local_size.iter().any(|value| *value == 0) {
            return Err(BackendError::new("SPIR-V LocalSize dimensions must be non-zero"));
        }
        Ok(Self { local_size })
    }
}

pub fn generate(program: &MirProgram, options: &SpirvOptions) -> Result<Vec<u32>, BackendError> {
    if options.local_size.iter().any(|value| *value == 0) {
        return Err(BackendError::new("SPIR-V LocalSize dimensions must be non-zero"));
    }
    let kernels: Vec<&MirFunction> = program
        .functions
        .iter()
        .filter(|function| function.neuro_flags.gpu())
        .collect();
    if kernels.is_empty() {
        return Err(BackendError::new(
            "no #[gpu] functions found for SPIR-V generation",
        ));
    }
    let mut em = Emitter::new();
    let mut tt = TypeTable::new();
    em.capability(CAP_SHADER);
    em.memory_model();
    for function in &kernels {
        scan_function(&mut em, function);
    }
    for function in kernels {
        let entry_id = em.id();
        if special::is_sdot(function) {
            special::emit_sdot(&mut em, &mut tt, function, entry_id)?;
        } else if special::is_coop(function) {
            special::emit_coop(&mut em, &mut tt, function, entry_id)?;
        } else {
            generic::emit_kernel(&mut em, &mut tt, function, options, entry_id)?;
        }
    }
    let words = em.finish();
    validate_words(&words)?;
    Ok(words)
}

pub fn generate_bytes(program: &MirProgram, options: &SpirvOptions) -> Result<Vec<u8>, BackendError> {
    let words = generate(program, options)?;
    let mut bytes = Vec::with_capacity(words.len().saturating_mul(4));
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    Ok(bytes)
}

pub fn validate_words(words: &[u32]) -> Result<(), BackendError> {
    validate::validate_words(words)
}

pub fn validate_bytes(bytes: &[u8]) -> Result<(), BackendError> {
    validate::validate_bytes(bytes)
}

fn scan_function(em: &mut Emitter, function: &MirFunction) {
    for info in &function.vregs {
        scan_ty(em, &info.ty);
    }
}

fn scan_ty(em: &mut Emitter, ty: &Ty) {
    match ty {
        Ty::Int(kind) => scan_int_bits(em, kind.bits()),
        Ty::F64 => em.capability(CAP_FLOAT64),
        Ty::Vector { element, .. } => match element {
            VectorElement::Int(kind) => scan_int_bits(em, kind.bits()),
            VectorElement::F64 => em.capability(CAP_FLOAT64),
            VectorElement::F32 => {}
        },
        Ty::Ptr(inner) | Ty::Ref(inner) | Ty::MutRef(inner) => scan_ty(em, inner),
        _ => {}
    }
}

fn scan_int_bits(em: &mut Emitter, bits: u32) {
    match bits {
        8 => em.capability(CAP_INT8),
        16 => em.capability(CAP_INT16),
        64 => em.capability(CAP_INT64),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
