use crate::ids::MirVReg;
use crate::opt_range::Range;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoundsProof {
    pub index: MirVReg,
    pub length: MirVReg,
    pub index_range: Range,
    pub length_range: Range,
}

impl BoundsProof {
    pub const fn new(
        index: MirVReg,
        length: MirVReg,
        index_range: Range,
        length_range: Range,
    ) -> Self {
        Self {
            index,
            length,
            index_range,
            length_range,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisjointProof {
    pub first_lo: i64,
    pub first_hi: i64,
    pub second_lo: i64,
    pub second_hi: i64,
}

impl DisjointProof {
    pub const fn new(
        first_lo: i64,
        first_len: i64,
        second_lo: i64,
        second_len: i64,
    ) -> Self {
        Self {
            first_lo,
            first_hi: first_lo.saturating_add(first_len).saturating_sub(1),
            second_lo,
            second_hi: second_lo.saturating_add(second_len).saturating_sub(1),
        }
    }

    pub fn checked(
        first_lo: i64,
        first_len: i64,
        second_lo: i64,
        second_len: i64,
    ) -> Option<Self> {
        let (first_lo, first_hi) =
            crate::proof_check::checked_span(first_lo, first_len).ok()?;
        let (second_lo, second_hi) =
            crate::proof_check::checked_span(second_lo, second_len).ok()?;
        let proof = Self {
            first_lo,
            first_hi,
            second_lo,
            second_hi,
        };
        crate::proof_check::check_disjoint(&proof).ok()?;
        Some(proof)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProofCertificate {
    Bounds(BoundsProof),
    Disjoint(DisjointProof),
}

impl ProofCertificate {
    pub fn bounds(proof: BoundsProof) -> Option<Self> {
        crate::proof_check::check_bounds(&proof).ok()?;
        Some(Self::Bounds(proof))
    }

    pub fn disjoint(proof: DisjointProof) -> Option<Self> {
        crate::proof_check::check_disjoint(&proof).ok()?;
        Some(Self::Disjoint(proof))
    }
}
