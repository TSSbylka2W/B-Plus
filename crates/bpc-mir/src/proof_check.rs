use crate::proof_cert::{BoundsProof, DisjointProof};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProofError {
    EmptyRange,
    NegativeIndex,
    NonPositiveLength,
    UpperBoundExceeded,
    Overflow,
    Overlap,
}

pub fn check_bounds(proof: &BoundsProof) -> Result<(), ProofError> {
    let index = proof.index_range;
    let length = proof.length_range;
    if index.lo > index.hi || length.lo > length.hi {
        return Err(ProofError::EmptyRange);
    }
    if index.lo < 0 {
        return Err(ProofError::NegativeIndex);
    }
    if length.lo <= 0 {
        return Err(ProofError::NonPositiveLength);
    }
    if index.hi >= length.lo {
        return Err(ProofError::UpperBoundExceeded);
    }
    Ok(())
}

pub fn check_disjoint(proof: &DisjointProof) -> Result<(), ProofError> {
    if proof.first_lo > proof.first_hi || proof.second_lo > proof.second_hi {
        return Err(ProofError::EmptyRange);
    }
    let first_before = proof.first_hi < proof.second_lo;
    let second_before = proof.second_hi < proof.first_lo;
    if first_before || second_before {
        Ok(())
    } else {
        Err(ProofError::Overlap)
    }
}

pub fn checked_span(base: i64, bytes: i64) -> Result<(i64, i64), ProofError> {
    if bytes <= 0 {
        return Err(ProofError::NonPositiveLength);
    }
    let end = base
        .checked_add(bytes)
        .and_then(|value| value.checked_sub(1))
        .ok_or(ProofError::Overflow)?;
    if end < base {
        return Err(ProofError::Overflow);
    }
    Ok((base, end))
}
