use crate::ids::MirVReg;
use crate::ir::{MirConst, MirFunction, MirInstr, MirProgram, MirSlot, MirTerminator};
use crate::opt_stage5_fixtures::small_function;
use crate::opt_stage5_tests::lower_raw;
use crate::validate_translation;

fn function<'a>(program: &'a mut MirProgram, name: &str) -> Option<&'a mut MirFunction> {
    program.functions.iter_mut().find(|item| item.name == name)
}

#[test]
fn translation_validation_accepts_identical_program() {
    let program =
        lower_raw("fn add(x: i64) -> i64 { return x + 1 }\nfn main() { print_i64(add(4)) }\n");
    let report = validate_translation(&program, &program);
    assert!(report.passed());
    assert!(report.checked >= 1);
}

#[test]
fn translation_validation_detects_changed_constant() {
    let mut after =
        lower_raw("fn add(x: i64) -> i64 { return x + 1 }\nfn main() { print_i64(add(4)) }\n");
    let Some(target) = function(&mut after, "add") else {
        panic!("missing add function")
    };
    for instr in &mut target.blocks[0].instrs {
        if let MirInstr::Const {
            value: MirConst::Int(bits),
            ..
        } = instr
            && *bits == 1
        {
            *bits = 2;
        }
    }
    let before =
        lower_raw("fn add(x: i64) -> i64 { return x + 1 }\nfn main() { print_i64(add(4)) }\n");
    let report = validate_translation(&before, &after);
    assert!(!report.passed());
    assert_ne!(report.mismatches.len(), 0);
}

#[test]
fn translation_validation_checks_branch_paths() {
    let source = "fn choose(x: i64) -> i64 { if x > 0 { return 10 } else { return 20 } }";
    let before = lower_raw(source);
    let mut after = lower_raw(source);
    let Some(target) = function(&mut after, "choose") else {
        panic!("missing choose function")
    };
    for block in &mut target.blocks {
        for instr in &mut block.instrs {
            if let MirInstr::Const {
                value: MirConst::Int(bits),
                ..
            } = instr
                && *bits == 20
            {
                *bits = 21;
            }
        }
    }
    let report = validate_translation(&before, &after);
    assert!(report.checked >= 1);
    assert!(!report.passed());
    assert_ne!(report.mismatches.len(), 0);
}

#[test]
fn translation_validation_checks_loop_iterations() {
    let source =
        "fn sum() -> i64 { var i: i64 = 0 var s: i64 = 0 while i < 16 { s += i i += 1 } return s }";
    let before = lower_raw(source);
    let mut after = lower_raw(source);
    let Some(target) = function(&mut after, "sum") else {
        panic!("missing sum function")
    };
    for block in &mut target.blocks {
        for instr in &mut block.instrs {
            if let MirInstr::Const {
                value: MirConst::Int(bits),
                ..
            } = instr
                && *bits == 16
            {
                *bits = 17;
            }
        }
    }
    let report = validate_translation(&before, &after);
    assert!(report.checked >= 1);
    assert!(!report.passed());
    assert_ne!(report.mismatches.len(), 0);
}

#[test]
fn closed_form_rewrite_defines_constant_loop_bound() {
    let program = crate::opt_stage5_tests::optimized(
        "fn loop_sum() -> i64 { var i: i64 = 0 var s: i64 = 0 while i < 4 { s += i + 7 * 3 i += 1 } return s }\nfn main() { print_i64(loop_sum()) }",
    );
    let target = crate::opt_stage5_tests::function(&program, "loop_sum");
    let Some((value, _)) = crate::opt_polyhedral_eval_tests::run_function(target, 0) else {
        panic!("loop_sum should evaluate")
    };
    assert_eq!(value, 90);
}

#[test]
fn linear_validator_accepts_simple_program() {
    let dest = MirVReg::new(0);
    let function = small_function(
        1,
        vec![MirInstr::Const {
            dest,
            value: MirConst::Int(5),
        }],
        dest,
    );
    let program = MirProgram {
        globals: Vec::new(),
        functions: vec![function],
        builtins: Vec::new(),
    };
    assert!(crate::verify_linear(&program, "linear.bplus").is_ok());
}

#[test]
fn linear_validator_rejects_small_cache_slot() {
    let dest = MirVReg::new(0);
    let mut function = small_function(
        1,
        vec![MirInstr::Const {
            dest,
            value: MirConst::Int(5),
        }],
        dest,
    );
    function.slots[0] = MirSlot {
        bytes: 32,
        align: 8,
        unique: false,
        disjoint: false,
    };
    let program = MirProgram {
        globals: Vec::new(),
        functions: vec![function],
        builtins: Vec::new(),
    };
    let error = match crate::verify_linear(&program, "linear.bplus") {
        Ok(()) => panic!("expected failure"),
        Err(error) => error,
    };
    assert!(error.diagnostics().iter().any(|item| item.id() == "E0710"));
}

#[test]
fn linear_validator_rejects_overlapping_copy() {
    let base = MirVReg::new(0);
    let alias = MirVReg::new(1);
    let offset = MirVReg::new(2);
    let mut function = small_function(
        3,
        vec![
            MirInstr::SlotAddr {
                dest: base,
                slot: crate::ids::MirSlotId::new(0),
            },
            MirInstr::SlotAddr {
                dest: alias,
                slot: crate::ids::MirSlotId::new(0),
            },
            MirInstr::Offset {
                dest: offset,
                base,
                bytes: 4,
            },
            MirInstr::MemCopy {
                dest: offset,
                source: alias,
                bytes: 8,
            },
        ],
        base,
    );
    function.slots[0] = MirSlot {
        bytes: 16,
        align: 8,
        unique: false,
        disjoint: false,
    };
    function.blocks[0].terminator = Some(MirTerminator::Return(Some(base)));
    let program = MirProgram {
        globals: Vec::new(),
        functions: vec![function],
        builtins: Vec::new(),
    };
    let error = match crate::verify_linear(&program, "linear.bplus") {
        Ok(()) => panic!("expected failure"),
        Err(error) => error,
    };
    assert!(error.diagnostics().iter().any(|item| item.id() == "E0715"));
}
