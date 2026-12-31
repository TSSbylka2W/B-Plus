use crate::smt_bv::{Arena, Gate, Lit};

pub struct CnfEncoder {
    clauses: Vec<Vec<i32>>,
    map: Vec<Option<i32>>,
    vars: i32,
}

impl CnfEncoder {
    pub fn from_assertions(arena: &Arena, assertions: &[Lit]) -> Option<Self> {
        let mut encoder = Self {
            clauses: vec![vec![1]],
            map: vec![None; arena.gates.len()],
            vars: 1,
        };
        if !encoder.map.is_empty() {
            encoder.map[0] = Some(-1);
        }
        for assertion in assertions {
            let lit = encoder.encode(arena, *assertion)?;
            encoder.clauses.push(vec![lit]);
        }
        Some(encoder)
    }

    pub fn num_vars(&self) -> usize {
        usize::try_from(self.vars).unwrap_or(0)
    }

    pub fn clauses(&self) -> Vec<Vec<i32>> {
        self.clauses.clone()
    }

    pub fn value(&self, lit: Lit, model: &[bool]) -> Option<bool> {
        let mapped = self.map.get(lit.node()).copied().flatten()?;
        let index = usize::try_from(mapped.abs()).ok()?;
        let raw = *model.get(index)?;
        let base = if mapped < 0 { !raw } else { raw };
        Some(if lit.inverted() { !base } else { base })
    }

    fn new_var(&mut self) -> i32 {
        self.vars = self.vars.saturating_add(1);
        self.vars
    }

    fn encode(&mut self, arena: &Arena, lit: Lit) -> Option<i32> {
        let id = lit.node();
        if let Some(mapped) = self.map.get(id).copied().flatten() {
            let signed = if lit.inverted() { -mapped } else { mapped };
            return Some(signed);
        }
        let gate = arena.gates.get(id).copied()?;
        let positive = match gate {
            Gate::Var(_) => {
                let var = self.new_var();
                self.map[id] = Some(var);
                var
            }
            Gate::And(a, b) => {
                let left = self.encode(arena, a)?;
                let right = self.encode(arena, b)?;
                let var = self.new_var();
                self.clauses.push(vec![-var, left]);
                self.clauses.push(vec![-var, right]);
                self.clauses.push(vec![var, -left, -right]);
                self.map[id] = Some(var);
                var
            }
            Gate::Xor(a, b) => {
                let left = self.encode(arena, a)?;
                let right = self.encode(arena, b)?;
                let var = self.new_var();
                self.clauses.push(vec![-var, left, right]);
                self.clauses.push(vec![-var, -left, -right]);
                self.clauses.push(vec![var, left, -right]);
                self.clauses.push(vec![var, -left, right]);
                self.map[id] = Some(var);
                var
            }
            Gate::Ite(cond, then_lit, else_lit) => {
                let c = self.encode(arena, cond)?;
                let t = self.encode(arena, then_lit)?;
                let e = self.encode(arena, else_lit)?;
                let var = self.new_var();
                self.clauses.push(vec![c, var, -e]);
                self.clauses.push(vec![c, -var, e]);
                self.clauses.push(vec![-c, var, -t]);
                self.clauses.push(vec![-c, -var, t]);
                self.map[id] = Some(var);
                var
            }
        };
        Some(if lit.inverted() { -positive } else { positive })
    }
}
