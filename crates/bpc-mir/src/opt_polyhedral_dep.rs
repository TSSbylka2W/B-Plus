use crate::ids::MirVReg;
use crate::opt_polyhedral_affine::{Affine, Symbol};
use crate::opt_polyhedral_env::{Access, Root};
use crate::opt_polyhedral_fm::{Feasibility, Linear, feasible};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct LevelDomain {
    pub start: Affine,
    pub end: Affine,
}

#[derive(Clone, Debug)]
pub struct Domain {
    pub levels: Vec<LevelDomain>,
    pub invariants: Vec<MirVReg>,
    pub bounds: HashMap<MirVReg, (i64, i64)>,
    pub disjoint_roots: HashSet<Root>,
}

impl Domain {
    pub fn new(
        levels: Vec<LevelDomain>,
        accesses: &[Access],
        bounds: HashMap<MirVReg, (i64, i64)>,
    ) -> Self {
        let mut invariants = Vec::new();
        for level in &levels {
            collect_invariants(&level.start, &mut invariants);
            collect_invariants(&level.end, &mut invariants);
        }
        for access in accesses {
            collect_invariants(&access.offset, &mut invariants);
        }
        invariants.sort_unstable();
        invariants.dedup();
        Self {
            levels,
            invariants,
            bounds,
            disjoint_roots: HashSet::new(),
        }
    }
}

fn collect_invariants(expr: &Affine, out: &mut Vec<MirVReg>) {
    for (symbol, _) in expr.terms() {
        if let Symbol::Invariant(reg) = symbol {
            out.push(reg);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    First,
    Second,
}

#[derive(Clone)]
pub struct System {
    pub levels_count: usize,
    pub variable_count: usize,
    pub invariants: HashMap<MirVReg, usize>,
    pub constraints: Vec<Linear>,
}

impl System {
    pub fn new(
        levels_count: usize,
        invariants: &[MirVReg],
        bounds: &HashMap<MirVReg, (i64, i64)>,
    ) -> Self {
        let mut map = HashMap::new();
        for (offset, reg) in invariants.iter().enumerate() {
            map.insert(*reg, levels_count.saturating_mul(2).saturating_add(offset));
        }
        let variable_count = levels_count
            .saturating_mul(2)
            .saturating_add(invariants.len());
        let mut constraints = Vec::new();
        for (reg, variable) in &map {
            if let Some((lo, hi)) = bounds.get(reg) {
                let mut upper = vec![0_i128; variable_count];
                if let Some(slot) = upper.get_mut(*variable) {
                    *slot = 1;
                }
                constraints.push(Linear::new(upper, i128::from(*hi)));
                let mut lower = vec![0_i128; variable_count];
                if let Some(slot) = lower.get_mut(*variable) {
                    *slot = -1;
                }
                constraints.push(Linear::new(lower, -i128::from(*lo)));
            }
        }
        Self {
            levels_count,
            variable_count,
            invariants: map,
            constraints,
        }
    }

    fn base_offset(&self, side: Side) -> usize {
        match side {
            Side::First => 0,
            Side::Second => self.levels_count,
        }
    }

    fn accumulate(&self, coeffs: &mut [i128], expr: &Affine, side: Side, sign: i128) -> Option<()> {
        for (symbol, coefficient) in expr.terms() {
            let variable = match symbol {
                Symbol::Index(level) => self
                    .base_offset(side)
                    .checked_add(usize::try_from(level).ok()?)?,
                Symbol::Invariant(reg) => *self.invariants.get(&reg)?,
            };
            let slot = coeffs.get_mut(variable)?;
            *slot = slot.checked_add(coefficient.checked_mul(sign)?)?;
        }
        Some(())
    }

    pub fn add_le(&mut self, left: (&Affine, Side), right: (&Affine, Side)) -> Option<()> {
        let mut coeffs = vec![0_i128; self.variable_count];
        self.accumulate(&mut coeffs, left.0, left.1, 1)?;
        self.accumulate(&mut coeffs, right.0, right.1, -1)?;
        let rhs = right
            .0
            .constant_value()
            .checked_sub(left.0.constant_value())?;
        self.constraints.push(Linear::new(coeffs, rhs));
        Some(())
    }

    pub fn add_domain(&mut self, levels: &[LevelDomain]) -> Option<()> {
        for (index, level) in levels.iter().enumerate() {
            let variable = Affine::index(u32::try_from(index).ok()?);
            let plus_one = variable.add(&Affine::constant(1))?;
            for side in [Side::First, Side::Second] {
                self.add_le((&level.start, side), (&variable, side))?;
                self.add_le((&plus_one, side), (&level.end, side))?;
            }
        }
        Some(())
    }

    pub fn add_equal(&mut self, first: Side, second: Side, dimension: usize) -> Option<()> {
        let variable = Affine::index(u32::try_from(dimension).ok()?);
        self.add_le((&variable, first), (&variable, second))?;
        self.add_le((&variable, second), (&variable, first))
    }

    pub fn add_strict(&mut self, first: Side, second: Side, dimension: usize) -> Option<()> {
        let variable = Affine::index(u32::try_from(dimension).ok()?);
        let plus_one = variable.add(&Affine::constant(1))?;
        self.add_le((&plus_one, first), (&variable, second))
    }

    pub fn add_lex_strict(&mut self, first: Side, second: Side, dimension: usize) -> Option<()> {
        for earlier in 0..dimension {
            self.add_equal(first, second, earlier)?;
        }
        self.add_strict(first, second, dimension)
    }

    pub fn add_overlap(&mut self, first: &Access, second: &Access) -> Option<()> {
        let second_margin = Affine::constant(second.width.checked_sub(1)?);
        let first_margin = Affine::constant(first.width.checked_sub(1)?);
        let second_upper = second.offset.add(&second_margin)?;
        self.add_le((&first.offset, Side::First), (&second_upper, Side::Second))?;
        let first_upper = first.offset.add(&first_margin)?;
        self.add_le((&second.offset, Side::Second), (&first_upper, Side::First))
    }

    pub fn classify(&self) -> Feasibility {
        feasible(self.variable_count, self.constraints.clone())
    }
}

pub fn domain_roots_may_alias(domain: &Domain, first: Root, second: Root) -> bool {
    if first == second {
        return true;
    }
    if domain.disjoint_roots.contains(&first) || domain.disjoint_roots.contains(&second) {
        return false;
    }
    false
}

fn may_share(domain: &Domain, first: &Access, second: &Access) -> bool {
    (first.write || second.write) && domain_roots_may_alias(domain, first.root, second.root)
}

fn overlap_system(domain: &Domain, first: &Access, second: &Access) -> Option<System> {
    let mut system = System::new(domain.levels.len(), &domain.invariants, &domain.bounds);
    system.add_domain(&domain.levels)?;
    system.add_overlap(first, second)?;
    Some(system)
}

pub fn tiling_legal(domain: &Domain, accesses: &[Access], first_tiled: usize) -> bool {
    let depth = domain.levels.len();
    if first_tiled >= depth {
        return false;
    }
    for first in accesses {
        for second in accesses {
            if !may_share(domain, first, second) {
                continue;
            }
            let Some(base) = overlap_system(domain, first, second) else {
                return false;
            };
            for dimension in 0..depth {
                let mut lex = base.clone();
                if lex
                    .add_lex_strict(Side::First, Side::Second, dimension)
                    .is_none()
                {
                    return false;
                }
                for reversed in first_tiled..depth {
                    let mut system = lex.clone();
                    if system
                        .add_strict(Side::Second, Side::First, reversed)
                        .is_none()
                    {
                        return false;
                    }
                    if system.classify() != Feasibility::Infeasible {
                        return false;
                    }
                }
            }
        }
    }
    true
}

pub fn interchange_legal(domain: &Domain, accesses: &[Access], inner: usize) -> bool {
    let depth = domain.levels.len();
    if inner.saturating_add(1) >= depth {
        return false;
    }
    for first in accesses {
        for second in accesses {
            if !may_share(domain, first, second) {
                continue;
            }
            let Some(mut system) = overlap_system(domain, first, second) else {
                return false;
            };
            let mut built = true;
            for earlier in 0..inner {
                built = built
                    && system
                        .add_equal(Side::First, Side::Second, earlier)
                        .is_some();
            }
            built = built
                && system
                    .add_strict(Side::First, Side::Second, inner)
                    .is_some();
            built = built
                && system
                    .add_strict(Side::Second, Side::First, inner.saturating_add(1))
                    .is_some();
            if !built {
                return false;
            }
            if system.classify() != Feasibility::Infeasible {
                return false;
            }
        }
    }
    true
}
