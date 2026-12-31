use crate::ids::MirVReg;
use crate::ir::{MirConst, MirInstr};
use crate::opt_stage5_fixtures::small_function;
use crate::proof_cert::{BoundsProof, DisjointProof, ProofCertificate};
use crate::proof_check::{ProofError, check_bounds, check_disjoint};
use crate::{Range, eliminate_bounds_checks_proved};

#[test]
fn bounds_checker_accepts_proved_interval() {
    let proof = BoundsProof::new(
        MirVReg::new(0),
        MirVReg::new(1),
        Range { lo: 0, hi: 7 },
        Range { lo: 8, hi: 8 },
    );
    assert_eq!(check_bounds(&proof), Ok(()));
}

#[test]
fn bounds_checker_rejects_tampered_interval() {
    let proof = BoundsProof::new(
        MirVReg::new(0),
        MirVReg::new(1),
        Range { lo: 0, hi: 8 },
        Range { lo: 8, hi: 8 },
    );
    assert_eq!(check_bounds(&proof), Err(ProofError::UpperBoundExceeded));
    assert!(ProofCertificate::bounds(proof).is_none());
}

#[test]
fn disjoint_checker_accepts_separated_spans() {
    let proof = DisjointProof::new(0, 16, 16, 8);
    assert_eq!(check_disjoint(&proof), Ok(()));
}

#[test]
fn disjoint_checker_rejects_overlap() {
    let proof = DisjointProof::new(0, 16, 15, 8);
    assert_eq!(check_disjoint(&proof), Err(ProofError::Overlap));
    assert!(ProofCertificate::disjoint(proof).is_none());
}

#[test]
fn checked_disjoint_rejects_overflow_and_overlap() {
    assert!(DisjointProof::checked(0, 16, 16, 8).is_some());
    assert!(DisjointProof::checked(0, i64::MAX, 1, 1).is_none());
    assert!(DisjointProof::checked(0, 16, 8, 8).is_none());
}

#[test]
fn bounds_elimination_emits_certificate() {
    let index = MirVReg::new(0);
    let length = MirVReg::new(1);
    let mut function = small_function(
        2,
        vec![
            MirInstr::Const {
                dest: length,
                value: MirConst::Int(8),
            },
            MirInstr::BoundsCheck { index, length },
        ],
        index,
    );
    function.params = vec![index];
    function.param_ranges = vec![Some((0, 7))];
    let certificates = eliminate_bounds_checks_proved(&mut function);
    assert_eq!(certificates.len(), 1);
    assert!(matches!(&certificates[0], ProofCertificate::Bounds(_)));
    assert!(
        function.blocks[0]
            .instrs
            .iter()
            .all(|instr| !matches!(instr, MirInstr::BoundsCheck { .. }))
    );
}

#[test]
fn bounds_elimination_keeps_unproved_check() {
    let index = MirVReg::new(0);
    let length = MirVReg::new(1);
    let mut function = small_function(
        2,
        vec![
            MirInstr::Const {
                dest: length,
                value: MirConst::Int(8),
            },
            MirInstr::BoundsCheck { index, length },
        ],
        index,
    );
    function.params = vec![index];
    function.param_ranges = vec![None];
    let certificates = eliminate_bounds_checks_proved(&mut function);
    assert_eq!(certificates.len(), 0);
    assert!(
        function.blocks[0]
            .instrs
            .iter()
            .any(|instr| matches!(instr, MirInstr::BoundsCheck { .. }))
    );
}
