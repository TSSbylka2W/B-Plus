use crate::ir::{MirFunction, MirProgram};
use crate::verify_dual_eval::{dual_evaluate, evaluate_function};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EquivalenceMismatch {
    pub function: String,
    pub input: u64,
    pub before: Option<u64>,
    pub after: Option<u64>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EquivalenceReport {
    pub function: String,
    pub checked: usize,
    pub skipped: usize,
    pub mismatches: Vec<EquivalenceMismatch>,
}

pub fn boundary_inputs() -> Vec<u64> {
    vec![
        0,
        1,
        u64::MAX,
        2,
        u64::MAX - 1,
        i64::MAX.cast_unsigned(),
        i64::MIN.cast_unsigned(),
        3,
        7,
        8,
        15,
        16,
        31,
        32,
        63,
        64,
        127,
        128,
        255,
        256,
        1_000,
        1_000_000,
        (i64::MAX - 1).cast_unsigned(),
        (i64::MIN + 1).cast_unsigned(),
        0x5555_5555_5555_5555,
        0xAAAA_AAAA_AAAA_AAAA,
    ]
}

fn evaluate_both(
    before: &MirFunction,
    after: &MirFunction,
    input: u64,
) -> (Option<u64>, Option<u64>) {
    let left = dual_evaluate(before, input).map(|pair| pair.0);
    let right = dual_evaluate(after, input).map(|pair| pair.0);
    (left, right)
}

pub fn check_equivalence(
    before: &MirFunction,
    after: &MirFunction,
    inputs: &[u64],
) -> EquivalenceReport {
    let mut report = EquivalenceReport {
        function: before.name.clone(),
        ..EquivalenceReport::default()
    };
    for &input in inputs {
        let (left, right) = evaluate_both(before, after, input);
        if left.is_none() && right.is_none() {
            report.skipped += 1;
            continue;
        }
        report.checked += 1;
        if left != right {
            report.mismatches.push(EquivalenceMismatch {
                function: before.name.clone(),
                input,
                before: left,
                after: right,
            });
        }
    }
    report
}

pub fn check_equivalence_with_reference(
    before: &MirFunction,
    after: &MirFunction,
    inputs: &[u64],
) -> EquivalenceReport {
    let mut report = EquivalenceReport {
        function: before.name.clone(),
        ..EquivalenceReport::default()
    };
    for &input in inputs {
        let left = evaluate_function(before, input);
        let right = evaluate_function(after, input);
        if left.is_none() && right.is_none() {
            report.skipped += 1;
            continue;
        }
        report.checked += 1;
        if left != right {
            report.mismatches.push(EquivalenceMismatch {
                function: before.name.clone(),
                input,
                before: left,
                after: right,
            });
        }
    }
    report
}

pub fn audit_equivalence_program(before: &MirProgram, after: &MirProgram) -> Vec<EquivalenceReport> {
    let inputs = boundary_inputs();
    let mut reports = Vec::new();
    for source in &before.functions {
        if source.secret {
            continue;
        }
        let Some(target) = after.functions.iter().find(|item| item.id == source.id) else {
            reports.push(EquivalenceReport {
                function: source.name.clone(),
                checked: 0,
                skipped: 0,
                mismatches: vec![EquivalenceMismatch {
                    function: source.name.clone(),
                    input: 0,
                    before: Some(0),
                    after: None,
                }],
            });
            continue;
        };
        reports.push(check_equivalence(source, target, &inputs));
    }
    reports
}
