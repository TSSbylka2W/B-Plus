use crate::smt_sat::{Clause, Solver, lit_index};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug)]
pub struct HeapItem {
    pub(crate) activity: f64,
    pub(crate) var: usize,
}

impl PartialEq for HeapItem {
    fn eq(&self, other: &Self) -> bool {
        self.var == other.var && self.activity.total_cmp(&other.activity) == Ordering::Equal
    }
}

impl Eq for HeapItem {}

impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        self.activity
            .total_cmp(&other.activity)
            .then_with(|| self.var.cmp(&other.var))
    }
}

impl Solver {
    pub(crate) fn bump_var(&mut self, var: usize) {
        if let Some(activity) = self.activity.get_mut(var) {
            *activity += self.var_inc;
            let updated = *activity;
            self.heap.push(HeapItem {
                activity: updated,
                var,
            });
        }
    }

    pub(crate) fn decay(&mut self) {
        self.var_inc /= 0.95;
        if self.var_inc <= 1e100 {
            return;
        }
        for activity in &mut self.activity {
            *activity *= 1e-100;
        }
        self.var_inc *= 1e-100;
        self.heap.clear();
        for var in 1..self.assigns.len() {
            if self.assigns[var] == 0 {
                self.heap.push(HeapItem {
                    activity: self.activity[var],
                    var,
                });
            }
        }
    }

    pub(crate) fn analyze(&mut self, conflict: usize) -> (Vec<i32>, usize) {
        let current = self.decision_level();
        let mut learned = vec![0];
        let mut path_count = 0_usize;
        let mut resolved = 0_i32;
        let mut clause_index = Some(conflict);
        let mut trail_index = self.trail.len();
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.seen.fill(0);
            self.stamp = 1;
        }
        let mark = self.stamp;
        loop {
            let Some(clause) = clause_index else {
                learned[0] = -resolved;
                break;
            };
            let literal_count = self.clauses[clause].lits.len();
            for position in 0..literal_count {
                let literal = self.clauses[clause].lits[position];
                if literal == resolved {
                    continue;
                }
                let var = usize::try_from(literal.unsigned_abs()).unwrap_or(0);
                if var == 0 || var >= self.seen.len() || self.seen[var] == mark {
                    continue;
                }
                let level = self.levels[var];
                if level == 0 {
                    continue;
                }
                self.seen[var] = mark;
                self.bump_var(var);
                if level >= current {
                    path_count += 1;
                } else {
                    learned.push(literal);
                }
            }
            while trail_index > 0 {
                trail_index -= 1;
                let literal = self.trail[trail_index];
                let var = usize::try_from(literal.unsigned_abs()).unwrap_or(0);
                if var != 0 && var < self.seen.len() && self.seen[var] == mark {
                    resolved = literal;
                    break;
                }
            }
            let var = usize::try_from(resolved.unsigned_abs()).unwrap_or(0);
            if var == 0 || var >= self.seen.len() {
                learned[0] = -resolved;
                break;
            }
            self.seen[var] = 0;
            path_count = path_count.saturating_sub(1);
            if path_count == 0 {
                learned[0] = -resolved;
                break;
            }
            clause_index = self.reasons[var];
        }
        let mut back_level = 0;
        let mut max_position = 1;
        for (position, &lit) in learned.iter().enumerate().skip(1) {
            let var = usize::try_from(lit.unsigned_abs()).unwrap_or(0);
            let level = self.levels[var];
            if level > back_level {
                back_level = level;
                max_position = position;
            }
        }
        if learned.len() > 1 && max_position != 1 {
            learned.swap(1, max_position);
        }
        (learned, back_level)
    }

    pub(crate) fn backtrack(&mut self, level: usize) {
        if self.decision_level() <= level {
            return;
        }
        let target = self
            .trail_lim
            .get(level)
            .copied()
            .unwrap_or(self.trail.len());
        let unassigned: Vec<i32> = self.trail.iter().skip(target).copied().collect();
        for literal in unassigned {
            let var = usize::try_from(literal.unsigned_abs()).unwrap_or(0);
            if var != 0 && var < self.assigns.len() {
                self.assigns[var] = 0;
                self.levels[var] = 0;
                self.reasons[var] = None;
                self.heap.push(HeapItem {
                    activity: self.activity[var],
                    var,
                });
            }
        }
        self.trail.truncate(target);
        self.trail_lim.truncate(level);
        self.qhead = self.trail.len();
    }

    pub(crate) fn add_learned(&mut self, lits: Vec<i32>) -> usize {
        let index = self.clauses.len();
        self.watches[lit_index(lits[0])].push(index);
        self.watches[lit_index(lits[1])].push(index);
        self.clauses.push(Clause { lits });
        index
    }

    pub(crate) fn pick_var(&mut self) -> Option<usize> {
        while let Some(item) = self.heap.pop() {
            let var = item.var;
            if var < self.assigns.len()
                && self.assigns[var] == 0
                && self.activity[var].to_bits() == item.activity.to_bits()
            {
                return Some(var);
            }
        }
        None
    }
}
