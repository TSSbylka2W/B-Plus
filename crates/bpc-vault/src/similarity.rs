use crate::bitplane::BitPlane;
use crate::model::Node;
use crate::store::NodeRef;
use crate::text::{combined_text, occurrences, stem};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

pub const SIMILARITY_THRESHOLD: f64 = 0.7;

fn bucket(token: &str) -> usize {
    let mut hash = FNV_OFFSET;
    for byte in token.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    usize::try_from(hash & 0xff).unwrap_or(0)
}

fn bitplane_from_text(text: &str) -> BitPlane {
    let mut plane = BitPlane::empty();
    for token in occurrences(text) {
        plane.insert(bucket(&token));
        let stemmed = stem(&token);
        if stemmed != token && stemmed.chars().count() >= 2 {
            plane.insert(bucket(&stemmed));
        }
    }
    plane
}

pub fn node_bitplane(node: &Node) -> BitPlane {
    let tags = node.tags.join(" ");
    bitplane_from_text(&combined_text(&node.id, &node.title, &tags, &node.body))
}

pub fn ref_bitplane(node: &NodeRef<'_>) -> BitPlane {
    let tags = node.tags.replace('\u{1f}', " ");
    bitplane_from_text(&combined_text(node.id, node.title, &tags, node.body))
}

fn fact_bitplane(node: &Node) -> BitPlane {
    let tags = node.tags.join(" ");
    let mut text = String::new();
    text.push_str(&node.title);
    text.push(' ');
    text.push_str(&tags);
    text.push(' ');
    text.push_str(&node.body);
    bitplane_from_text(&text)
}

pub fn plane_similarity(left: &BitPlane, right: &BitPlane) -> f64 {
    let union = left.union(right).count();
    if union == 0 {
        return 1.0;
    }
    let intersection = left.intersect(right).count();
    let inter = f64::from(u32::try_from(intersection).unwrap_or(u32::MAX));
    let total = f64::from(u32::try_from(union).unwrap_or(u32::MAX));
    inter / total
}

pub fn fact_similarity(left: &Node, right: &Node) -> f64 {
    plane_similarity(&fact_bitplane(left), &fact_bitplane(right))
}

#[cfg(test)]
mod tests {
    use super::{fact_similarity, node_bitplane, plane_similarity};
    use crate::model::Node;

    #[test]
    fn similar_facts_share_bitplane_mass() {
        let old = Node::new(
            "mem-old",
            3,
            "addr check",
            &["memory"],
            "addr must never be <= 0; addr == 0 is invalid.",
        );
        let new = Node::new(
            "mem-new",
            3,
            "addr check",
            &["memory"],
            "addr must never be <= 0; addr == 0 is invalid now.",
        );
        assert!(fact_similarity(&old, &new) > 0.8);
        let plane = node_bitplane(&old);
        assert_eq!(plane_similarity(&plane, &plane), 1.0);
    }
}
