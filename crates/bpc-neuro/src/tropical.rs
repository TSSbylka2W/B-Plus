use crate::stdp::error_penalty;
use bpc_vault::Vault;
use std::collections::BTreeMap;

pub const NEG_INFINITY: i64 = i64::MIN / 4;
pub const PATCH_PREFIX: &str = "patch:";
const REWARD_BASE: i64 = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Tropical(i64);

impl Default for Tropical {
    fn default() -> Self {
        Self(NEG_INFINITY)
    }
}

impl Tropical {
    pub fn new(value: i64) -> Self {
        if value <= NEG_INFINITY {
            Self(NEG_INFINITY)
        } else {
            Self(value)
        }
    }

    pub fn zero() -> Self {
        Self(NEG_INFINITY)
    }

    pub fn one() -> Self {
        Self(0)
    }

    pub fn value(self) -> i64 {
        self.0
    }

    pub fn is_zero(self) -> bool {
        self.0 == NEG_INFINITY
    }

    #[must_use]
    pub fn join(self, other: Self) -> Self {
        Self(self.0.max(other.0))
    }

    #[must_use]
    pub fn times(self, other: Self) -> Self {
        if self.is_zero() || other.is_zero() {
            Self::zero()
        } else {
            Self::new(self.0.saturating_add(other.0))
        }
    }
}

pub fn max_plus_matvec(
    matrix: &[Tropical],
    rows: usize,
    cols: usize,
    vector: &[Tropical],
) -> Vec<Tropical> {
    let mut out = Vec::with_capacity(rows);
    for row in 0..rows {
        let start = row.saturating_mul(cols);
        let end = start.saturating_add(cols);
        let Some(slice) = matrix.get(start..end) else {
            out.push(Tropical::zero());
            continue;
        };
        let mut acc = Tropical::zero();
        for (&weight, &input) in slice.iter().zip(vector.iter()) {
            acc = acc.join(weight.times(input));
        }
        out.push(acc);
    }
    out
}

pub fn max_plus_matmul(
    left: &[Tropical],
    right: &[Tropical],
    rows: usize,
    inner: usize,
    cols: usize,
) -> Vec<Tropical> {
    let mut out = vec![Tropical::zero(); rows.saturating_mul(cols)];
    for row in 0..rows {
        for col in 0..cols {
            let mut acc = Tropical::zero();
            for step in 0..inner {
                let first = left
                    .get(row.saturating_mul(inner).saturating_add(step))
                    .copied()
                    .unwrap_or_default();
                let second = right
                    .get(step.saturating_mul(cols).saturating_add(col))
                    .copied()
                    .unwrap_or_default();
                acc = acc.join(first.times(second));
            }
            if let Some(slot) = out.get_mut(row.saturating_mul(cols).saturating_add(col)) {
                *slot = acc;
            }
        }
    }
    out
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HyperEdge {
    pub from: usize,
    pub to: usize,
    pub requires: Vec<usize>,
    pub weight: Tropical,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Geodesic {
    pub distances: Vec<Tropical>,
    pub parents: Vec<Option<usize>>,
}

#[derive(Clone, Debug, Default)]
pub struct CompilerGraph {
    nodes: BTreeMap<String, usize>,
    labels: Vec<String>,
    edges: Vec<HyperEdge>,
}

impl CompilerGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ensure_node(&mut self, label: &str) -> usize {
        if let Some(index) = self.nodes.get(label) {
            return *index;
        }
        let index = self.labels.len();
        self.labels.push(label.to_owned());
        self.nodes.insert(label.to_owned(), index);
        index
    }

    pub fn node_index(&self, label: &str) -> Option<usize> {
        self.nodes.get(label).copied()
    }

    pub fn node_label(&self, index: usize) -> Option<&str> {
        self.labels.get(index).map(String::as_str)
    }

    pub fn edges(&self) -> &[HyperEdge] {
        &self.edges
    }

    pub fn add_hyperlink(&mut self, from: &str, requires: &[&str], to: &str, weight: i64) -> usize {
        let from_index = self.ensure_node(from);
        let to_index = self.ensure_node(to);
        let requires_index = requires
            .iter()
            .map(|item| self.ensure_node(item))
            .collect::<Vec<_>>();
        self.edges.push(HyperEdge {
            from: from_index,
            to: to_index,
            requires: requires_index,
            weight: Tropical::new(weight),
        });
        to_index
    }

    pub fn geodesic_from(&self, sources: &[&str]) -> Geodesic {
        let mut distances = vec![Tropical::zero(); self.labels.len()];
        let mut parents = vec![None; self.labels.len()];
        for source in sources {
            if let Some(index) = self.node_index(source) {
                distances[index] = Tropical::one();
            }
        }
        let limit = self.labels.len().max(1);
        for _ in 0..limit {
            let mut changed = false;
            for edge in &self.edges {
                let origin = distances.get(edge.from).copied().unwrap_or_default();
                if origin.is_zero() {
                    continue;
                }
                let ready = edge.requires.iter().all(|requirement| {
                    distances
                        .get(*requirement)
                        .copied()
                        .is_some_and(|value| !value.is_zero())
                });
                if !ready {
                    continue;
                }
                let candidate = origin.times(edge.weight);
                let current = distances.get(edge.to).copied().unwrap_or_default();
                if candidate > current {
                    if let Some(slot) = distances.get_mut(edge.to) {
                        *slot = candidate;
                    }
                    if let Some(slot) = parents.get_mut(edge.to) {
                        *slot = Some(edge.from);
                    }
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        Geodesic { distances, parents }
    }

    pub fn path(&self, source: &str, target: &str) -> Option<Vec<String>> {
        let geodesic = self.geodesic_from(&[source]);
        let target_index = self.node_index(target)?;
        let distance = geodesic
            .distances
            .get(target_index)
            .copied()
            .unwrap_or_default();
        if distance.is_zero() {
            return None;
        }
        let mut path = Vec::new();
        let mut cursor = Some(target_index);
        for _ in 0..=self.labels.len() {
            let Some(index) = cursor else {
                break;
            };
            path.push(self.labels.get(index)?.clone());
            cursor = geodesic.parents.get(index).copied().flatten();
        }
        path.reverse();
        Some(path)
    }

    pub fn nearest_patch(&self, source: &str) -> Option<(String, Tropical, Vec<String>)> {
        let geodesic = self.geodesic_from(&[source]);
        let mut best: Option<(String, Tropical)> = None;
        for (index, label) in self.labels.iter().enumerate() {
            if !label.starts_with(PATCH_PREFIX) {
                continue;
            }
            let distance = geodesic.distances.get(index).copied().unwrap_or_default();
            if distance.is_zero() {
                continue;
            }
            if best.as_ref().is_none_or(|(_, current)| distance > *current) {
                best = Some((label.clone(), distance));
            }
        }
        let (label, distance) = best?;
        let path = self.path(source, &label).unwrap_or_default();
        Some((label, distance, path))
    }
}

fn error_code_label(id: &str) -> Option<String> {
    let bytes = id.as_bytes();
    if bytes.len() != 5 || bytes[0] != b'e' {
        return None;
    }
    if !bytes[1..].iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(id.to_ascii_uppercase())
}

#[cfg(test)]
#[path = "tropical_tests.rs"]
mod tests;
mod tropical_ext1;
pub use self::tropical_ext1::*;
