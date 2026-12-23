use crate::ast::{binary, call, ident, integer};
use crate::egraph::EGraph;
use crate::egraph_node::{Node, Op, passthrough};
use bpc_parser::ast::Expr;

impl EGraph {
    #[must_use]
    pub fn extract(&self, id: usize) -> Option<(Expr, u32)> {
        let mut best: Vec<Option<(u32, Node)>> = vec![None; self.classes.len()];
        for _ in 0..=self.classes.len() {
            let mut changed = false;
            for class in 0..self.classes.len() {
                if self.find(class) != class {
                    continue;
                }
                for node in &self.classes[class] {
                    let mut total = node.cost();
                    let mut ready = true;
                    if let Some(children) = node.children() {
                        for child in children {
                            if let Some((cost, _)) =
                                best.get(self.find(child)).and_then(Option::as_ref)
                            {
                                total = total.saturating_add(*cost);
                            } else {
                                ready = false;
                                break;
                            }
                        }
                    }
                    if ready && best[class].as_ref().is_none_or(|(cost, _)| total < *cost) {
                        best[class] = Some((total, node.clone()));
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let (cost, node) = best.get(self.find(id)).cloned().flatten()?;
        let expr = self.render(&node, &best, 0)?;
        Some((expr, cost))
    }

    fn render(&self, node: &Node, best: &[Option<(u32, Node)>], depth: usize) -> Option<Expr> {
        if depth > 128 {
            return None;
        }
        Some(match node {
            Node::Const(value) => integer(*value),
            Node::Var(name) => ident(name),
            Node::Bin(op, a, b) => {
                let child = |id: usize| -> Option<Expr> {
                    let (_, selected) = best.get(self.find(id)).and_then(Option::as_ref)?;
                    self.render(selected, best, depth + 1)
                };
                let left = child(*a)?;
                let right = child(*b)?;
                match op {
                    Op::Max => call(ident("max_i64"), vec![left, right]),
                    Op::Min => call(ident("min_i64"), vec![left, right]),
                    _ => binary(passthrough(*op), left, right),
                }
            }
        })
    }
}
