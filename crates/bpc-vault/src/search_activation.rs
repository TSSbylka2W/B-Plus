use crate::bitplane::BitPlane;
use crate::fields::DocFields;
use crate::store::VaultRef;
use std::collections::BTreeMap;

pub const ACTIVATION_SCALE: f64 = 0.35;
const MAX_ACTIVATED: usize = 3;
const MIN_OVERLAP: usize = 2;

fn count_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn spreading_boost(seeds: &[(usize, BitPlane, f64)], index: usize, plane: &BitPlane) -> f64 {
    seeds
        .iter()
        .filter(|(seed_index, _, _)| *seed_index != index)
        .filter_map(|(_, seed_plane, seed_weight)| {
            let bits = seed_plane.intersect(plane).count();
            if bits < MIN_OVERLAP {
                return None;
            }
            let overlap = count_f64(bits.min(32));
            let factor = 1.0 + (seed_weight.max(0.0).sqrt() * 0.15).min(1.5);
            Some(overlap * ACTIVATION_SCALE * factor)
        })
        .sum()
}

pub fn activation_map(
    docs: &[&DocFields],
    view: &VaultRef<'_>,
    seeds: &[(usize, BitPlane, f64)],
) -> BTreeMap<usize, f64> {
    let mut activated: Vec<(usize, f64)> = Vec::new();
    for doc in docs {
        let Some(node) = view.nodes.get(doc.index) else {
            continue;
        };
        if node.layer != 3 && node.layer != 4 {
            continue;
        }
        if node.id.starts_with("tree-project-") || node.id.starts_with("pipeline-") {
            continue;
        }
        let boost = spreading_boost(seeds, doc.index, &doc.plane);
        if boost > 0.0 {
            activated.push((doc.index, boost));
        }
    }
    activated.sort_by(|left, right| {
        right
            .1
            .total_cmp(&left.1)
            .then_with(|| left.0.cmp(&right.0))
    });
    activated.truncate(MAX_ACTIVATED);
    activated.into_iter().collect()
}
