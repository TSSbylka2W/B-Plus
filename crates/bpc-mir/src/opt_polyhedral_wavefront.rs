use crate::opt_polyhedral_affine::Affine;
use crate::opt_polyhedral_dep::{Domain, Side, System, domain_roots_may_alias};
use crate::opt_polyhedral_env::Access;
use crate::opt_polyhedral_fm::Feasibility;

pub fn wavefront_legal(domain: &Domain, accesses: &[Access]) -> bool {
    if domain.levels.len() != 2 {
        return false;
    }
    let Some(sum) = Affine::index(0).add(&Affine::index(1)) else {
        return false;
    };
    let Some(sum_plus_one) = sum.add(&Affine::constant(1)) else {
        return false;
    };
    for first in accesses {
        for second in accesses {
            if !(first.write || second.write)
                || !domain_roots_may_alias(domain, first.root, second.root)
            {
                continue;
            }
            let Some(base) = dependence_system(domain, first, second) else {
                return false;
            };
            for dimension in 0..2 {
                let mut system = base.clone();
                let mut built = true;
                for earlier in 0..dimension {
                    built = built
                        && system
                            .add_equal(Side::First, Side::Second, earlier)
                            .is_some();
                }
                built = built
                    && system
                        .add_strict(Side::First, Side::Second, dimension)
                        .is_some();
                built = built
                    && system
                        .add_le((&sum_plus_one, Side::Second), (&sum, Side::First))
                        .is_some();
                if !built || system.classify() != Feasibility::Infeasible {
                    return false;
                }
            }
        }
    }
    true
}

fn dependence_system(domain: &Domain, first: &Access, second: &Access) -> Option<System> {
    let mut system = System::new(domain.levels.len(), &domain.invariants, &domain.bounds);
    system.add_domain(&domain.levels)?;
    system.add_overlap(first, second)?;
    Some(system)
}
