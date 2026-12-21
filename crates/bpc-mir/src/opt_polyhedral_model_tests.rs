use crate::ids::MirVReg;
use crate::opt_polyhedral_affine::{Affine, Symbol};
use crate::opt_polyhedral_dep::{Domain, LevelDomain, interchange_legal, tiling_legal};
use crate::opt_polyhedral_env::{Access, Root};
use crate::opt_polyhedral_fm::{Feasibility, Linear, feasible};
use std::collections::HashMap;

fn access(offset: Affine, write: bool) -> Access {
    Access {
        root: Root::Slot(crate::ids::MirSlotId::new(0)),
        offset,
        width: 8,
        write,
    }
}

fn domain() -> Domain {
    let levels = vec![LevelDomain {
        start: Affine::constant(0),
        end: Affine::invariant(MirVReg::new(0)),
    }];
    Domain::new(levels, &[], HashMap::new())
}

fn two_level_domain() -> Domain {
    let levels = vec![
        LevelDomain {
            start: Affine::constant(0),
            end: Affine::invariant(MirVReg::new(0)),
        },
        LevelDomain {
            start: Affine::constant(0),
            end: Affine::constant(8),
        },
    ];
    Domain::new(levels, &[], HashMap::new())
}

fn scaled(level: u32, factor: i128, constant: i128) -> Affine {
    Affine::index(level)
        .scale(factor)
        .and_then(|expr| expr.add(&Affine::constant(constant)))
        .unwrap_or_else(|| Affine::constant(constant))
}

#[test]
fn fourier_motzkin_detects_infeasible_and_feasible() {
    let impossible = vec![Linear::new(vec![1, 0], -1), Linear::new(vec![-1, 0], -1)];
    assert_eq!(feasible(2, impossible), Feasibility::Infeasible);
    let possible = vec![
        Linear::new(vec![1, 0], 4),
        Linear::new(vec![0, 1], 4),
        Linear::new(vec![-1, -1], -1),
    ];
    assert_eq!(feasible(2, possible), Feasibility::Feasible);
    let integer_strict = vec![
        Linear::new(vec![8, -8], 7),
        Linear::new(vec![-8, 8], 7),
        Linear::new(vec![-1, 1], -1),
    ];
    assert_eq!(feasible(2, integer_strict), Feasibility::Infeasible);
    let half_integer = vec![Linear::new(vec![2], 1), Linear::new(vec![-2], -1)];
    assert_eq!(feasible(1, half_integer), Feasibility::Infeasible);
    let fractional_vertex = vec![
        Linear::new(vec![1, 1], 1),
        Linear::new(vec![-1, -1], -1),
        Linear::new(vec![1, -1], 0),
        Linear::new(vec![-1, 1], 0),
    ];
    assert_eq!(feasible(2, fractional_vertex), Feasibility::Infeasible);
    let malformed = vec![Linear::new(vec![1, 0], 0)];
    assert_eq!(feasible(1, malformed), Feasibility::Unknown);
}

#[test]
fn tiling_accepts_independent_nests_and_rejects_dependences() {
    let independent = vec![access(
        scaled(0, 64, 0)
            .add(&Affine::index(1))
            .unwrap_or_else(|| scaled(0, 64, 0)),
        false,
    )];
    let domain = two_level_domain();
    assert!(tiling_legal(&domain, &independent, 0));
    let dependent = vec![
        access(scaled(0, 64, 0), true),
        access(
            scaled(0, 64, 0)
                .add(&Affine::index(1))
                .and_then(|expr| expr.add(&Affine::constant(-64)))
                .unwrap_or_else(|| scaled(0, 64, 0)),
            false,
        ),
    ];
    assert!(!tiling_legal(&domain, &dependent, 1));
}

#[test]
fn interchange_checks_dependence_direction() {
    let domain = bounded_two_level_domain();
    let independent = vec![
        access(scaled(0, 64, 0), false),
        access(scaled(0, 64, 0), true),
    ];
    assert!(interchange_legal(&domain, &independent, 0));
    let inner_only = vec![
        access(scaled(1, 8, 0), true),
        access(scaled(1, 8, 0), false),
    ];
    assert!(interchange_legal(&domain, &inner_only, 0));
    let forward = vec![
        access(scaled(0, 8, 0), true),
        access(scaled(0, 8, -8), false),
    ];
    assert!(!interchange_legal(&domain, &forward, 0));
}

fn bounded_two_level_domain() -> Domain {
    let levels = vec![
        LevelDomain {
            start: Affine::constant(0),
            end: Affine::constant(8),
        },
        LevelDomain {
            start: Affine::constant(0),
            end: Affine::constant(8),
        },
    ];
    Domain::new(levels, &[], HashMap::new())
}

#[test]
fn fusion_dependence_query_tracks_cross_iteration_aliasing() {
    let domain = domain();
    let written = vec![access(scaled(0, 8, 0), true)];
    let same_index = vec![access(scaled(0, 8, 0), false)];
    let earlier = vec![access(scaled(0, 8, -8), false)];
    let future = vec![access(scaled(0, 8, 8), false)];
    assert!(fusion_legal(&domain, &written, &same_index));
    assert!(fusion_legal(&domain, &written, &earlier));
    assert!(!fusion_legal(&domain, &written, &future));
    assert_eq!(Symbol::Index(0), Symbol::Index(0));
}

#[test]
fn affine_model_keeps_scaled_terms() {
    let expr = Affine::index(0)
        .scale(64)
        .and_then(|item| item.add(&Affine::index(1)))
        .unwrap_or_else(|| Affine::constant(0));
    assert_eq!(expr.coefficient(Symbol::Index(0)), 64);
    assert_eq!(expr.coefficient(Symbol::Index(1)), 1);
    assert_eq!(expr.constant_value(), 0);
}

fn fusion_legal(domain: &Domain, first: &[Access], second: &[Access]) -> bool {
    crate::opt_polyhedral_fusion::fusion_legal(domain, first, second)
}
