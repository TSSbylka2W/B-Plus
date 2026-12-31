use crate::bitplane::BitPlane;
use crate::model::{Node, Vault};
use crate::root::{ROOT_LAYER, is_protected_node, is_root_id, root_node};

impl Vault {
    pub fn root(&self) -> Option<&Node> {
        self.nodes.first().filter(|node| is_protected_node(node))
    }

    pub fn ensure_root(&mut self) -> bool {
        if self
            .nodes
            .first()
            .is_some_and(|node| is_root_id(&node.id) && node.immutable && node.layer == ROOT_LAYER)
        {
            return false;
        }
        if let Some(position) = self.nodes.iter().position(|node| is_root_id(&node.id)) {
            let mut node = self.nodes.remove(position);
            node.layer = ROOT_LAYER;
            node.immutable = true;
            self.nodes.insert(0, node);
        } else {
            self.nodes.insert(0, root_node());
        }
        self.rebuild_index();
        true
    }

    pub fn move_tree_to_tail(&mut self) {
        let Some(first_tree) = self
            .nodes
            .iter()
            .position(|node| node.id.starts_with("tree-project-"))
        else {
            return;
        };
        let mixed = self
            .nodes
            .iter()
            .skip(first_tree)
            .any(|node| !node.id.starts_with("tree-project-"));
        if !mixed {
            return;
        }
        let (normal, tree): (Vec<Node>, Vec<Node>) = self
            .nodes
            .drain(..)
            .partition(|node| !node.id.starts_with("tree-project-"));
        self.nodes = normal;
        self.nodes.extend(tree);
        self.rebuild_index();
    }

    pub fn touch_nodes(&mut self, ids: &[String], stamp: u64) -> usize {
        let mut touched = 0_usize;
        for node in &mut self.nodes {
            if is_protected_node(node) {
                continue;
            }
            if ids.iter().any(|id| id == &node.id) {
                node.hits = node.hits.saturating_add(1);
                if stamp > node.stamp {
                    node.stamp = stamp;
                }
                touched += 1;
            }
        }
        touched
    }

    pub fn layer_mask(&self, layers: u8) -> BitPlane {
        let mut mask = BitPlane::empty();
        for (index, plane) in self.layer_index.iter().enumerate() {
            if layers & (1_u8 << index) != 0 {
                mask.union_assign(plane);
            }
        }
        if self
            .nodes
            .first()
            .is_some_and(|node| is_root_id(&node.id) || node.immutable)
        {
            mask.insert(0);
        }
        mask
    }
}
