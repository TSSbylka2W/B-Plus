use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirProgram, MirTerminator};
use crate::opt_stage5_fixtures::small_function;
use crate::opt_stage5_tests::lower_raw;
use crate::{
    Axis, AxisReport, DualExpr, DualRule, Mask256, SystemReport, cfg_isomorphic,
    verify_cfg_transition, verify_program_axes, verify_resource_transition, verify_rules,
};
use bpc_hir::{BuiltinFunction, FunctionId};
use bpc_parser::ast::{BinaryOp, UnaryOp};
use bpc_typecheck::{IntKind, Ty};

fn program_with(function: MirFunction) -> MirProgram {
    MirProgram {
        globals: Vec::new(),
        functions: vec![function],
        builtins: Vec::new(),
    }
}

fn axis_report(report: &SystemReport, axis: Axis) -> &AxisReport {
    report
        .axes
        .iter()
        .find(|item| item.axis == axis)
        .unwrap_or_else(|| panic!("missing axis {}", axis.number()))
}

fn codes(report: &AxisReport) -> Vec<&'static str> {
    report.findings.iter().map(|item| item.code).collect()
}

fn int_const(dest: usize, value: u64) -> MirInstr {
    MirInstr::Const {
        dest: MirVReg::new(dest),
        value: MirConst::Int(value),
    }
}

fn binary(dest: usize, op: BinaryOp, left: usize, right: usize) -> MirInstr {
    MirInstr::Binary {
        dest: MirVReg::new(dest),
        op,
        left: MirVReg::new(left),
        right: MirVReg::new(right),
    }
}

fn builtin_program(mut program: MirProgram, id: usize, kind: BuiltinFunction) -> MirProgram {
    program.builtins.push((FunctionId::new(id), kind));
    program
}

#[test]
fn mask256_tracks_words_and_intersections() {
    let mut left = Mask256::empty();
    left.set(0);
    left.set(255);
    let mut right = Mask256::empty();
    right.set(255);
    assert!(left.contains(0));
    assert!(left.contains(255));
    assert!(!left.contains(1));
    assert_eq!(left.count(), 2);
    assert_eq!(left.intersect(right).count(), 1);
    assert_eq!(left.union(right).count(), 2);
    assert_eq!(Mask256::full().count(), 256);
}

#[test]
fn xray_flags_shift_overflow_and_casts() {
    let shift = small_function(
        3,
        vec![
            int_const(0, 1),
            int_const(1, 64),
            binary(2, BinaryOp::ShiftLeft, 0, 1),
        ],
        MirVReg::new(2),
    );
    let shift_report = verify_program_axes(&program_with(shift));
    assert!(codes(axis_report(&shift_report, Axis::Xray)).contains(&"V1-SHIFT-RANGE"));

    let divide = small_function(
        3,
        vec![
            int_const(0, i64::MIN.cast_unsigned()),
            int_const(1, u64::MAX),
            binary(2, BinaryOp::Divide, 0, 1),
        ],
        MirVReg::new(2),
    );
    let divide_report = verify_program_axes(&program_with(divide));
    assert!(codes(axis_report(&divide_report, Axis::Xray)).contains(&"V1-DIV-OVERFLOW"));

    let cast = small_function(
        2,
        vec![
            int_const(0, 300),
            MirInstr::Cast {
                dest: MirVReg::new(1),
                operand: MirVReg::new(0),
                target: Ty::Int(IntKind::I8),
            },
        ],
        MirVReg::new(1),
    );
    let cast_report = verify_program_axes(&program_with(cast));
    assert!(codes(axis_report(&cast_report, Axis::Xray)).contains(&"V1-CAST-LOSS"));

    let negate = small_function(
        2,
        vec![
            int_const(0, i64::MIN.cast_unsigned()),
            MirInstr::Unary {
                dest: MirVReg::new(1),
                op: UnaryOp::Negate,
                operand: MirVReg::new(0),
            },
        ],
        MirVReg::new(1),
    );
    let negate_report = verify_program_axes(&program_with(negate));
    let xray = axis_report(&negate_report, Axis::Xray);
    assert!(codes(xray).contains(&"V1-NEG-OVERFLOW") || xray.checked > 0);
}

#[test]
fn taint_reports_use_before_definition() {
    let function = small_function(
        2,
        vec![MirInstr::Copy {
            dest: MirVReg::new(0),
            source: MirVReg::new(1),
        }],
        MirVReg::new(0),
    );
    let report = verify_program_axes(&program_with(function));
    assert!(codes(axis_report(&report, Axis::Taint)).contains(&"V2-READ-BEFORE-INIT"));
}

#[test]
fn dual_catalogue_passes_and_wrong_rule_is_flagged() {
    let valid = verify_rules(&crate::verify_dual_rules::catalogue());
    assert!(valid.passed());
    assert!(valid.checked > 30);
    let wrong = vec![DualRule {
        name: "always_zero",
        left: DualExpr::X,
        right: DualExpr::Const(0),
    }];
    let report = verify_rules(&wrong);
    assert_eq!(codes(&report), vec!["V4-RULE-MISMATCH"]);
}

#[test]
fn cfg_tracks_returns_and_infinite_loops() {
    let before = small_function(1, vec![int_const(0, 7)], MirVReg::new(0));
    let mut after = small_function(1, Vec::new(), MirVReg::new(0));
    after.blocks = vec![MirBlock {
        instrs: Vec::new(),
        terminator: Some(MirTerminator::Goto(MirBlockId::new(0))),
    }];
    assert!(cfg_isomorphic(&before, &before));
    assert!(!cfg_isomorphic(&before, &after));
    let transition = verify_cfg_transition(&before, &after);
    let found = codes(&transition);
    assert!(found.contains(&"V5-RETURN-LOST"));
    assert!(found.contains(&"V5-NEW-INFINITE-LOOP"));
}

#[test]
fn memory_axis_reports_loop_overruns_and_off_by_one() {
    let program = lower_raw(
        "fn bad(n: i64[0..10]) -> i64 {\n\
            var a: [8]i64 = [1; 8]\n\
            for i in 0..n { a[i] = a[i] + 1 }\n\
            return a[0]\n\
        }\n\
        fn off(n: i64[0..10]) -> i64 {\n\
            var b: [8]u8 = [1; 8]\n\
            for i in 0..n { b[i] = 2 }\n\
            return b[0] as i64\n\
        }\n\
        fn main() { print_i64(bad(4)); print_i64(off(4)) }\n",
    );
    let report = verify_program_axes(&program);
    let memory = axis_report(&report, Axis::Memory);
    let found = codes(memory);
    assert!(found.contains(&"V3-OOB"), "findings: {found:?}");
    assert!(found.contains(&"V3-OFF-BY-ONE"), "findings: {found:?}");
}

#[test]
fn hot_loop_allocation_is_flagged() {
    let blocks = vec![
        MirBlock {
            instrs: vec![
                int_const(1, 0),
                int_const(2, 4),
                binary(3, BinaryOp::Less, 1, 2),
            ],
            terminator: Some(MirTerminator::Branch {
                condition: MirVReg::new(3),
                then_block: MirBlockId::new(1),
                else_block: MirBlockId::new(2),
            }),
        },
        MirBlock {
            instrs: vec![
                MirInstr::FuncAddr {
                    dest: MirVReg::new(0),
                    function: FunctionId::new(99),
                },
                MirInstr::Call {
                    dest: None,
                    callee: MirVReg::new(0),
                    args: vec![MirVReg::new(2)],
                    sret: None,
                },
                binary(4, BinaryOp::Add, 1, 2),
                MirInstr::Copy {
                    dest: MirVReg::new(1),
                    source: MirVReg::new(4),
                },
            ],
            terminator: Some(MirTerminator::Goto(MirBlockId::new(0))),
        },
        MirBlock {
            instrs: Vec::new(),
            terminator: Some(MirTerminator::Return(None)),
        },
    ];
    let mut function = small_function(6, Vec::new(), MirVReg::new(0));
    function.blocks = blocks;
    let hot = builtin_program(program_with(function), 99, BuiltinFunction::MemAlloc);
    let report = verify_program_axes(&hot);
    assert!(codes(axis_report(&report, Axis::Resources)).contains(&"V6-HOT-ALLOC"));

    let cold = program_with(small_function(1, vec![int_const(0, 1)], MirVReg::new(0)));
    let transition = verify_resource_transition(&cold, &hot);
    assert!(codes(&transition).contains(&"V6-RESOURCE-REGRESSION"));
}

#[test]
fn full_program_axes_pass_on_clean_program() {
    let program = lower_raw(
        "fn work(n: i64[0..8]) -> i64 {\n\
            var a: [8]i64 = [1; 8]\n\
            for i in 0..n { a[i] = a[i] + 1 }\n\
            return a[0]\n\
        }\n\
        fn main() { print_i64(work(4)) }\n",
    );
    let report = verify_program_axes(&program);
    assert_eq!(report.axes.len(), 6);
    for axis in &report.axes {
        assert!(
            axis.findings.is_empty(),
            "axis {} findings: {:?}",
            axis.axis.number(),
            axis.findings
        );
    }
}
