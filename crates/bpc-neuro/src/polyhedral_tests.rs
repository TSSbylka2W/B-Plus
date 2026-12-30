use super::{
    AffineForm, Bounds, Constraint, IntegerProgram, SpikeDomain, VECTOR_LANES, lattice_aligned,
    residue_mod, tile_windows,
};

#[test]
fn affine_range_handles_negative_coefficients() {
    let bounds = Bounds::from_sizes(&[4, 5]);
    let form = AffineForm {
        constant: 10,
        coeffs: [3, -2, 0, 0],
    };
    let range = bounds.form_range(&form).expect("bounded form");
    assert_eq!(range.min, 10 - 2 * 4);
    assert_eq!(range.max, 10 + 3 * 3);
    assert_eq!(form.eval(&[2, 3, 0, 0]), Some(10));
    assert!(bounds.contains(&[3, 4, 0, 0]));
    assert!(!bounds.contains(&[3, 5, 0, 0]));
    assert_eq!(bounds.point_count(), Some(20));
    assert_eq!(bounds.points(100).len(), 20);
}

#[test]
fn integer_program_solves_bounded_lattice_optimum() {
    let bounds = Bounds::from_sizes(&[4, 5]);
    let constraints = vec![Constraint::new(
        AffineForm {
            constant: 0,
            coeffs: [2, 1, 0, 0],
        },
        6,
    )];
    let program = IntegerProgram {
        bounds,
        constraints,
        objective: AffineForm {
            constant: 0,
            coeffs: [3, 2, 0, 0],
        },
        maximize: true,
    };
    let solution = program.solve().expect("feasible optimum");
    assert_eq!(solution.value, 11);
    assert_eq!(solution.point[..2], [1, 4]);
    let minimizer = IntegerProgram {
        objective: AffineForm {
            constant: 0,
            coeffs: [1, 1, 0, 0],
        },
        constraints: vec![
            Constraint::new(
                AffineForm {
                    constant: 0,
                    coeffs: [-1, -1, 0, 0],
                },
                -2,
            ),
            Constraint::new(
                AffineForm {
                    constant: 0,
                    coeffs: [2, 1, 0, 0],
                },
                6,
            ),
        ],
        maximize: false,
        bounds: Bounds::from_sizes(&[4, 5]),
    };
    assert_eq!(minimizer.solve().map(|item| item.value), Some(2));
}

#[test]
fn alignment_proof_requires_divisible_coefficients() {
    let aligned = AffineForm {
        constant: 64,
        coeffs: [8, 16, 0, 0],
    };
    assert_eq!(residue_mod(&aligned, 8), Some(0));
    assert!(lattice_aligned(&aligned, 8));
    let offset = AffineForm {
        constant: 4,
        coeffs: [8, 16, 0, 0],
    };
    assert_eq!(residue_mod(&offset, 8), Some(4));
    assert!(!lattice_aligned(&offset, 8));
    let mixed = AffineForm {
        constant: 0,
        coeffs: [1, 8, 0, 0],
    };
    assert_eq!(residue_mod(&mixed, 8), None);
    assert_eq!(residue_mod(&aligned, 0), None);
}

#[test]
fn tiling_windows_cover_every_lane_exactly_once() {
    for length in [0_usize, 1, 7, 8, 31, 32, 33, 256, 300] {
        let windows = tile_windows(length);
        let total: usize = windows.iter().map(|item| item.len).sum();
        assert_eq!(total, length);
        let mut cursor = 0_usize;
        for window in &windows {
            assert_eq!(window.start, cursor);
            assert_eq!(window.lane_aligned, cursor.is_multiple_of(VECTOR_LANES));
            cursor += window.len;
        }
        assert_eq!(cursor, length);
    }
}

#[test]
fn spike_domain_checks_pair_indices() {
    let domain = SpikeDomain {
        inputs: 4,
        outputs: 3,
    };
    assert_eq!(domain.index(2, 1), Some(7));
    assert_eq!(domain.index(4, 1), None);
    assert_eq!(domain.index(2, 3), None);
    let bounds = domain.bounds();
    assert!(bounds.contains(&[3, 2, 0, 0]));
    assert!(!bounds.contains(&[4, 2, 0, 0]));
}
