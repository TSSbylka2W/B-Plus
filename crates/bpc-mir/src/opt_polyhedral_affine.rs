use crate::ids::MirVReg;
use std::collections::BTreeMap;

const MAX_TERMS: usize = 12;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Symbol {
    Index(u32),
    Invariant(MirVReg),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Affine {
    constant: i128,
    terms: BTreeMap<Symbol, i128>,
}

impl Affine {
    pub fn constant(value: i128) -> Self {
        Self {
            constant: value,
            terms: BTreeMap::new(),
        }
    }

    pub fn index(level: u32) -> Self {
        let mut terms = BTreeMap::new();
        terms.insert(Symbol::Index(level), 1);
        Self { constant: 0, terms }
    }

    pub fn invariant(reg: MirVReg) -> Self {
        let mut terms = BTreeMap::new();
        terms.insert(Symbol::Invariant(reg), 1);
        Self { constant: 0, terms }
    }

    fn combine(&self, other: &Self, factor: i128) -> Option<Self> {
        let constant = self
            .constant
            .checked_add(other.constant.checked_mul(factor)?)?;
        let mut terms = self.terms.clone();
        for (symbol, coefficient) in &other.terms {
            let scaled = coefficient.checked_mul(factor)?;
            let existing = terms.get(symbol).copied().unwrap_or(0);
            let total = existing.checked_add(scaled)?;
            if total == 0 {
                terms.remove(symbol);
            } else {
                terms.insert(*symbol, total);
                if terms.len() > MAX_TERMS {
                    return None;
                }
            }
        }
        Some(Self { constant, terms })
    }

    pub fn add(&self, other: &Self) -> Option<Self> {
        self.combine(other, 1)
    }

    pub fn subtract(&self, other: &Self) -> Option<Self> {
        self.combine(other, -1)
    }

    pub fn scale(&self, factor: i128) -> Option<Self> {
        let constant = self.constant.checked_mul(factor)?;
        let mut terms = BTreeMap::new();
        for (symbol, coefficient) in &self.terms {
            let scaled = coefficient.checked_mul(factor)?;
            if scaled != 0 {
                terms.insert(*symbol, scaled);
            }
        }
        Some(Self { constant, terms })
    }

    pub fn as_constant(&self) -> Option<i128> {
        if self.terms.is_empty() {
            Some(self.constant)
        } else {
            None
        }
    }

    pub fn constant_value(&self) -> i128 {
        self.constant
    }

    pub fn coefficient(&self, symbol: Symbol) -> i128 {
        self.terms.get(&symbol).copied().unwrap_or(0)
    }

    pub fn terms(&self) -> impl Iterator<Item = (Symbol, i128)> + '_ {
        self.terms
            .iter()
            .map(|(symbol, coefficient)| (*symbol, *coefficient))
    }
}
