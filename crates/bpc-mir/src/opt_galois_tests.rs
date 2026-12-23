use crate::ids::{MirBlockId, MirVReg};
use crate::ir::{MirBlock, MirConst, MirFunction, MirInstr, MirTerminator, MirVRegInfo};
use crate::opt_galois_conn::{abstract_values, concretizes, galois_adjoint, is_upper_bound};
use crate::opt_galois_widen::{narrow_fact, widen_fact, widen_range};
use crate::opt_lattice::{Congruence, Fact};
use crate::opt_range::Range;
use bpc_parser::ast::BinaryOp;
use bpc_typecheck::{IntKind, Ty};

#[test]
fn threshold_widening_lands_on_comparison_constants() {
    let thresholds = [-3_i64, 5, 10];
    let current = Range { lo: 0, hi: 0 };
    let incoming = Range { lo: 0, hi: 2 };
    assert_eq!(
        widen_range(current, incoming, &thresholds),
        Range { lo: 0, hi: 5 }
    );
    let next = Range { lo: 0, hi: 7 };
    assert_eq!(
        widen_range(current, next, &thresholds),
        Range { lo: 0, hi: 10 }
    );
    let negative = Range { lo: -3, hi: 0 };
    assert_eq!(
        widen_range(current, negative, &thresholds),
        Range { lo: -3, hi: 0 }
    );
    let fact = widen_fact(
        Fact::from_range(Range { lo: 0, hi: 0 }),
        Fact::constant_bits(2),
        &thresholds,
    );
    assert_eq!(fact.range, Range { lo: 0, hi: 5 });
}

#[test]
fn narrowing_intersects_ranges_and_gains_known_bits() {
    let current = Fact {
        range: Range { lo: 0, hi: 100 },
        congruence: Congruence::top(),
        bits: crate::opt_lattice::KnownBits::top(),
    };
    let incoming = Fact::from_range(Range { lo: 4, hi: 8 });
    let narrowed = narrow_fact(current, incoming);
    assert_eq!(narrowed.range, Range { lo: 4, hi: 8 });
    assert!(narrowed.bits.zeros != 0 || narrowed.bits.ones != 0);
    assert!(concretizes(narrowed, 4));
    assert!(!concretizes(narrowed, 2));
    let disjoint = Fact::from_range(Range { lo: 200, hi: 300 });
    assert_eq!(narrow_fact(current, disjoint), current);
}

#[test]
fn alpha_gamma_form_a_galois_connection_on_samples() {
    let values = [0_i64, 2, 4, 8];
    let precise = abstract_values(&values);
    assert!(is_upper_bound(precise, &values));
    for value in values {
        assert!(concretizes(precise, value));
    }
    let wide = Fact::from_range(Range { lo: -100, hi: 100 });
    assert!(is_upper_bound(wide, &values));
    assert!(galois_adjoint(precise, wide));
    let too_narrow = Fact::from_range(Range { lo: 0, hi: 1 });
    assert!(!is_upper_bound(too_narrow, &values));
    assert!(!galois_adjoint(precise, too_narrow));
    assert!(is_upper_bound(precise, &[2, 4]));
    assert!(!is_upper_bound(precise, &[1]));
    assert!(!is_upper_bound(precise, &[12]));
}

fn loop_function() -> MirFunction {
    let i64_ty = Ty::Int(IntKind::I64);
    let reg = |index: usize| MirVReg::new(index);
    let instrs0 = vec![
        MirInstr::Const {
            dest: reg(1),
            value: MirConst::Int(0),
        },
        MirInstr::Const {
            dest: reg(4),
            value: MirConst::Int(2),
        },
        MirInstr::Const {
            dest: reg(5),
            value: MirConst::Int(10),
        },
    ];
    let header = vec![
        MirInstr::Const {
            dest: reg(6),
            value: MirConst::Int(10),
        },
        MirInstr::Binary {
            dest: reg(2),
            op: BinaryOp::Less,
            left: reg(1),
            right: reg(6),
        },
    ];
    let body = vec![MirInstr::Binary {
        dest: reg(1),
        op: BinaryOp::Add,
        left: reg(1),
        right: reg(4),
    }];
    MirFunction {
        id: bpc_hir::FunctionId::new(0),
        def: bpc_resolver::DefId::new(0),
        name: "loop".to_owned(),
        params: Vec::new(),
        param_ranges: Vec::new(),
        param_min_lengths: Vec::new(),
        return_range: None,
        total: false,
        secret: false,
        algebra: bpc_hir::AlgebraMode::None,
        neuro_flags: bpc_hir::NeuroFlags::NONE,
        sret: None,
        return_type: i64_ty.clone(),
        vregs: vec![
            MirVRegInfo {
                ty: i64_ty,
                unique: false,
                disjoint: false
            };
            7
        ],
        slots: Vec::new(),
        blocks: vec![
            MirBlock {
                instrs: instrs0,
                terminator: Some(MirTerminator::Goto(MirBlockId::new(1))),
            },
            MirBlock {
                instrs: header,
                terminator: Some(MirTerminator::Branch {
                    condition: reg(2),
                    then_block: MirBlockId::new(2),
                    else_block: MirBlockId::new(3),
                }),
            },
            MirBlock {
                instrs: body,
                terminator: Some(MirTerminator::Goto(MirBlockId::new(1))),
            },
            MirBlock {
                instrs: Vec::new(),
                terminator: Some(MirTerminator::Return(Some(reg(1)))),
            },
        ],
        entry: MirBlockId::new(0),
    }
}

#[test]
fn galois_fixpoint_tracks_even_counter_and_narrows_range() {
    let function = loop_function();
    let states = crate::opt_galois::galois_states(&function);
    let header = states[1].as_ref().expect("header state");
    let counter = header[1];
    assert_eq!(counter.congruence.modulus, 2);
    assert_eq!(counter.congruence.remainder, 0);
    assert!(counter.range.lo >= 0);
    let bounded = Fact::from_range(Range { lo: 0, hi: 10 });
    let narrowed = narrow_fact(counter, bounded);
    assert_eq!(narrowed.range, Range { lo: 0, hi: 10 });
    assert_eq!(narrowed.congruence.modulus, 2);
    let exit = states[3].as_ref().expect("exit state");
    assert_eq!(exit[1].congruence.modulus, 2);
}
