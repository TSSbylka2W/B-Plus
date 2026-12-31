use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Lit(u32);

impl Lit {
    pub const FALSE: Self = Self(0);
    pub const TRUE: Self = Self(1);

    #[must_use]
    pub const fn not(self) -> Self {
        Self(self.0 ^ 1)
    }

    pub const fn node(self) -> usize {
        (self.0 >> 1) as usize
    }

    pub const fn inverted(self) -> bool {
        self.0 & 1 != 0
    }

}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Gate {
    Var(usize),
    And(Lit, Lit),
    Xor(Lit, Lit),
    Ite(Lit, Lit, Lit),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Bv {
    pub bits: [Lit; 64],
}

pub struct Arena {
    pub(crate) gates: Vec<Gate>,
    intern: HashMap<Gate, Lit>,
    vars: usize,
    pub(crate) width: usize,
    pub(crate) abstract_mul: bool,
    uf_mul: HashMap<(Bv, Bv), Bv>,
}

impl Default for Arena {
    fn default() -> Self {
        Self::new()
    }
}

impl Arena {
    pub fn new() -> Self {
        Self::for_width(64)
    }

    pub fn for_width(width: u32) -> Self {
        let width = usize::try_from(width).unwrap_or(64).clamp(1, 64);
        Self {
            gates: vec![Gate::Var(0)],
            intern: HashMap::new(),
            vars: 0,
            width,
            abstract_mul: false,
            uf_mul: HashMap::new(),
        }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn set_abstract_mul(&mut self, enabled: bool) {
        self.abstract_mul = enabled;
    }

    pub(crate) fn fit(&self, mut value: Bv) -> Bv {
        for bit in value.bits.iter_mut().skip(self.width) {
            *bit = Lit::FALSE;
        }
        value
    }

    pub fn bv_const_width(&self, value: u64) -> Bv {
        self.fit(Self::bv_const(value))
    }

    pub fn uf_mul(&mut self, a: &Bv, b: &Bv) -> Option<Bv> {
        if let Some(value) = Self::is_const(a)
            && let Some(other) = Self::is_const(b)
        {
            return Some(self.bv_const_width(value.wrapping_mul(other)));
        }
        let (first, second) = if a.bits <= b.bits {
            (a.clone(), b.clone())
        } else {
            (b.clone(), a.clone())
        };
        if let Some(existing) = self.uf_mul.get(&(first.clone(), second.clone())) {
            return Some(existing.clone());
        }
        let fresh = self.bv_var();
        self.uf_mul.insert((first, second), fresh.clone());
        Some(fresh)
    }

    fn intern_gate(&mut self, gate: Gate) -> Lit {
        if let Some(lit) = self.intern.get(&gate) {
            return *lit;
        }
        let node = self.gates.len();
        if node > (u32::MAX >> 1) as usize {
            return Lit::FALSE;
        }
        self.gates.push(gate);
        let Ok(node) = u32::try_from(node) else {
            return Lit::FALSE;
        };
        let lit = Lit(node << 1);
        self.intern.insert(gate, lit);
        lit
    }

    pub fn gate_count(&self) -> usize {
        self.gates.len()
    }

    pub fn var(&mut self) -> Lit {
        let index = self.vars;
        self.vars = self.vars.saturating_add(1);
        self.intern_gate(Gate::Var(index))
    }

    pub fn bv_var(&mut self) -> Bv {
        let mut bits = [Lit::FALSE; 64];
        for bit in bits.iter_mut().take(self.width) {
            *bit = self.var();
        }
        Bv { bits }
    }

    pub fn bv_const(value: u64) -> Bv {
        let mut bits = [Lit::FALSE; 64];
        for (index, bit) in bits.iter_mut().enumerate() {
            if (value >> index) & 1 != 0 {
                *bit = Lit::TRUE;
            }
        }
        Bv { bits }
    }

    pub fn and(&mut self, a: Lit, b: Lit) -> Lit {
        if a == Lit::FALSE || b == Lit::FALSE || a == b.not() {
            return Lit::FALSE;
        }
        if a == Lit::TRUE {
            return b;
        }
        if b == Lit::TRUE || a == b {
            return a;
        }
        let (left, right) = if a < b { (a, b) } else { (b, a) };
        self.intern_gate(Gate::And(left, right))
    }

    pub fn or(&mut self, a: Lit, b: Lit) -> Lit {
        self.and(a.not(), b.not()).not()
    }

    pub fn xor(&mut self, a: Lit, b: Lit) -> Lit {
        if a == Lit::FALSE {
            return b;
        }
        if b == Lit::FALSE {
            return a;
        }
        if a == Lit::TRUE {
            return b.not();
        }
        if b == Lit::TRUE {
            return a.not();
        }
        if a == b {
            return Lit::FALSE;
        }
        if a == b.not() {
            return Lit::TRUE;
        }
        let (left, right) = if a < b { (a, b) } else { (b, a) };
        self.intern_gate(Gate::Xor(left, right))
    }

    pub fn ite(&mut self, cond: Lit, then_lit: Lit, else_lit: Lit) -> Lit {
        if cond == Lit::TRUE {
            return then_lit;
        }
        if cond == Lit::FALSE {
            return else_lit;
        }
        if then_lit == else_lit {
            return then_lit;
        }
        if then_lit == Lit::TRUE && else_lit == Lit::FALSE {
            return cond;
        }
        if then_lit == Lit::FALSE && else_lit == Lit::TRUE {
            return cond.not();
        }
        if cond == then_lit {
            return self.or(cond, else_lit);
        }
        if cond == else_lit {
            return self.and(cond, then_lit);
        }
        self.intern_gate(Gate::Ite(cond, then_lit, else_lit))
    }

}


