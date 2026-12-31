use crate::smt_sat_learn::HeapItem;
use std::collections::BinaryHeap;

#[derive(Debug)]
pub enum SatResult {
    Sat(Vec<bool>),
    Unsat,
    Unknown,
}

pub struct Clause {
    pub(crate) lits: Vec<i32>,
}

pub struct Solver {
    pub(crate) clauses: Vec<Clause>,
    pub(crate) watches: Vec<Vec<usize>>,
    pub(crate) assigns: Vec<i8>,
    pub(crate) levels: Vec<usize>,
    pub(crate) reasons: Vec<Option<usize>>,
    pub(crate) trail: Vec<i32>,
    pub(crate) trail_lim: Vec<usize>,
    pub(crate) qhead: usize,
    pub(crate) activity: Vec<f64>,
    pub(crate) var_inc: f64,
    pub(crate) conflicts: usize,
    pub(crate) budget: usize,
    pub(crate) unsat: bool,
    pub(crate) seen: Vec<u32>,
    pub(crate) stamp: u32,
    pub(crate) heap: BinaryHeap<HeapItem>,
}

pub fn lit_index(lit: i32) -> usize {
    let var = usize::try_from(lit.unsigned_abs()).unwrap_or(0);
    let base = var.saturating_sub(1).saturating_mul(2);
    if lit > 0 { base } else { base + 1 }
}

fn normalize_clause(raw: Vec<i32>) -> Option<Vec<i32>> {
    let mut lits = raw;
    lits.sort_by_key(|lit| (lit.unsigned_abs(), *lit));
    lits.dedup();
    for pair in lits.windows(2) {
        if pair[0].unsigned_abs() == pair[1].unsigned_abs() && pair[0] == -pair[1] {
            return None;
        }
    }
    Some(lits)
}

impl Solver {
    fn new(num_vars: usize, raw_clauses: Vec<Vec<i32>>, budget: usize) -> Self {
        let lookup = num_vars.saturating_add(1);
        let mut solver = Self {
            clauses: Vec::new(),
            watches: vec![Vec::new(); num_vars.saturating_mul(2)],
            assigns: vec![0; lookup],
            levels: vec![0; lookup],
            reasons: vec![None; lookup],
            trail: Vec::new(),
            trail_lim: Vec::new(),
            qhead: 0,
            activity: vec![0.0; lookup],
            var_inc: 1.0,
            conflicts: 0,
            budget,
            unsat: false,
            seen: vec![0; lookup],
            stamp: 0,
            heap: BinaryHeap::new(),
        };
        let mut units = Vec::new();
        for clause in raw_clauses {
            let Some(lits) = normalize_clause(clause) else {
                continue;
            };
            if lits.is_empty() {
                solver.unsat = true;
                continue;
            }
            for lit in &lits {
                let var = usize::try_from(lit.unsigned_abs()).unwrap_or(0);
                if var < lookup {
                    solver.activity[var] += 1.0;
                }
            }
            if lits.len() == 1 {
                units.push(lits[0]);
                continue;
            }
            let index = solver.clauses.len();
            solver.watches[lit_index(lits[0])].push(index);
            solver.watches[lit_index(lits[1])].push(index);
            solver.clauses.push(Clause { lits });
        }
        for var in 1..lookup {
            solver.heap.push(HeapItem {
                activity: solver.activity[var],
                var,
            });
        }
        for unit in units {
            if !solver.enqueue(unit, None) {
                solver.unsat = true;
            }
        }
        solver
    }

    pub(crate) fn decision_level(&self) -> usize {
        self.trail_lim.len()
    }

    pub(crate) fn value(&self, lit: i32) -> i8 {
        let var = usize::try_from(lit.unsigned_abs()).unwrap_or(0);
        let Some(assigned) = self.assigns.get(var).copied() else {
            return 0;
        };
        if assigned == 0 {
            0
        } else if lit > 0 {
            assigned
        } else {
            -assigned
        }
    }

    pub(crate) fn enqueue(&mut self, lit: i32, reason: Option<usize>) -> bool {
        let value = self.value(lit);
        if value == 1 {
            return true;
        }
        if value == -1 {
            return false;
        }
        let var = usize::try_from(lit.unsigned_abs()).unwrap_or(0);
        if var >= self.assigns.len() {
            return false;
        }
        self.assigns[var] = if lit > 0 { 1 } else { -1 };
        self.levels[var] = self.decision_level();
        self.reasons[var] = reason;
        self.trail.push(lit);
        true
    }

    fn propagate(&mut self) -> Option<usize> {
        while self.qhead < self.trail.len() {
            let assigned = self.trail[self.qhead];
            self.qhead += 1;
            let false_lit = -assigned;
            let watch_index = lit_index(false_lit);
            let pending = std::mem::take(&mut self.watches[watch_index]);
            let mut kept = Vec::with_capacity(pending.len());
            let mut iter = pending.into_iter();
            let mut conflict = None;
            while let Some(clause_index) = iter.next() {
                let len = self.clauses[clause_index].lits.len();
                if len < 2 {
                    kept.push(clause_index);
                    continue;
                }
                if self.clauses[clause_index].lits[0] != false_lit {
                    let swapped = if self.clauses[clause_index].lits[1] == false_lit {
                        Some(1)
                    } else {
                        self.clauses[clause_index]
                            .lits
                            .iter()
                            .position(|lit| *lit == false_lit)
                    };
                    if let Some(position) = swapped {
                        self.clauses[clause_index].lits.swap(0, position);
                    } else {
                        continue;
                    }
                }
                let other = self.clauses[clause_index].lits[1];
                if self.value(other) == 1 {
                    kept.push(clause_index);
                    continue;
                }
                let mut moved = false;
                for position in 2..len {
                    let candidate = self.clauses[clause_index].lits[position];
                    if self.value(candidate) != -1 {
                        self.clauses[clause_index].lits.swap(1, position);
                        let new_watch = self.clauses[clause_index].lits[1];
                        self.watches[lit_index(new_watch)].push(clause_index);
                        moved = true;
                        break;
                    }
                }
                if moved {
                    continue;
                }
                kept.push(clause_index);
                if self.value(other) == -1 || !self.enqueue(other, Some(clause_index)) {
                    conflict = Some(clause_index);
                    kept.extend(iter);
                    break;
                }
            }
            self.watches[watch_index] = kept;
            if conflict.is_some() {
                return conflict;
            }
        }
        None
    }

    fn model(&self) -> Vec<bool> {
        self.assigns
            .iter()
            .map(|assigned| *assigned == 1)
            .collect()
    }

    fn solve(mut self) -> SatResult {
        if self.unsat {
            return SatResult::Unsat;
        }
        loop {
            if let Some(conflict) = self.propagate() {
                self.conflicts = self.conflicts.saturating_add(1);
                if self.conflicts > self.budget {
                    return SatResult::Unknown;
                }
                if self.decision_level() == 0 {
                    return SatResult::Unsat;
                }
                let (learned, back_level) = self.analyze(conflict);
                self.backtrack(back_level);
                if learned.len() == 1 {
                    if !self.enqueue(learned[0], None) {
                        return SatResult::Unsat;
                    }
                } else {
                    let index = self.add_learned(learned);
                    let asserting = self.clauses[index].lits[0];
                    if !self.enqueue(asserting, Some(index)) {
                        return SatResult::Unsat;
                    }
                }
                self.decay();
                continue;
            }
            let Some(var) = self.pick_var() else {
                return SatResult::Sat(self.model());
            };
            self.trail_lim.push(self.trail.len());
            let literal = -i32::try_from(var).unwrap_or(0);
            if !self.enqueue(literal, None) {
                return SatResult::Unsat;
            }
        }
    }
}

pub fn solve(num_vars: usize, clauses: Vec<Vec<i32>>, budget: usize) -> SatResult {
    Solver::new(num_vars, clauses, budget).solve()
}
