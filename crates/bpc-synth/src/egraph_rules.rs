use crate::egraph::EGraph;
use crate::egraph_node::{Algebra, Node, Op};

impl EGraph {
    pub(crate) fn identities(
        &mut self,
        owner: usize,
        op: Op,
        a: usize,
        b: usize,
        ca: Option<i64>,
        cb: Option<i64>,
    ) -> bool {
        let same = self.find(a) == self.find(b);
        let zero = self.add_node(&Node::Const(0));
        let target = match op {
            Op::Add | Op::Sub | Op::Shl | Op::Shr if cb == Some(0) => Some(a),
            Op::Add | Op::Or if ca == Some(0) => Some(b),
            Op::Sub | Op::Xor if same => Some(zero),
            Op::Mul if ca == Some(0) || cb == Some(0) => Some(zero),
            Op::Mul if cb == Some(1) => Some(a),
            Op::Mul if ca == Some(1) => Some(b),
            Op::Max if same || cb == Some(i64::MIN) => Some(a),
            Op::Max if ca == Some(i64::MIN) => Some(b),
            Op::Min if same || cb == Some(i64::MAX) => Some(a),
            Op::Min if ca == Some(i64::MAX) => Some(b),
            Op::And if same || cb == Some(-1) => Some(a),
            Op::And if ca == Some(-1) => Some(b),
            Op::And if ca == Some(0) || cb == Some(0) => Some(zero),
            Op::Or if same || cb == Some(0) => Some(a),
            Op::Xor if cb == Some(0) => Some(a),
            Op::Xor if ca == Some(0) => Some(b),
            _ => None,
        };
        target.is_some_and(|id| self.union(owner, id))
    }

    pub(crate) fn collapse(
        &mut self,
        owner: usize,
        op: Op,
        a: usize,
        b: usize,
        ca: Option<i64>,
        cb: Option<i64>,
    ) -> bool {
        let Some(outer) = cb else {
            return if let Some(constant) = ca
                && matches!(op, Op::Add | Op::Mul | Op::And | Op::Or | Op::Xor)
            {
                let node = self.add_node(&Node::Const(constant));
                self.replace(owner, &Node::Bin(op, b, node))
            } else {
                false
            };
        };
        let nodes = self.classes[self.find(a)].clone();
        for node in nodes {
            let Node::Bin(inner_op, left, right) = node else {
                continue;
            };
            let Some(inner) = self.class_const(right) else {
                continue;
            };
            let (target_op, Some(value)) = (match (op, inner_op) {
                (Op::Add, Op::Add) => (Op::Add, inner.checked_add(outer)),
                (Op::Sub, Op::Add) => (Op::Add, inner.checked_sub(outer)),
                (Op::Add, Op::Sub) => (Op::Add, outer.checked_sub(inner)),
                (Op::Sub, Op::Sub) => (Op::Sub, inner.checked_add(outer)),
                (Op::Mul, Op::Mul) => (Op::Mul, inner.checked_mul(outer)),
                (Op::Shl, Op::Shl) => (Op::Shl, inner.checked_add(outer)),
                (Op::Shr, Op::Shr) => (Op::Shr, inner.checked_add(outer)),
                (Op::And, Op::And) => (Op::And, Some(inner & outer)),
                (Op::Or, Op::Or) => (Op::Or, Some(inner | outer)),
                (Op::Xor, Op::Xor) => (Op::Xor, Some(inner ^ outer)),
                _ => continue,
            }) else {
                continue;
            };
            if matches!(target_op, Op::Shl | Op::Shr) && !(0..32).contains(&value) {
                continue;
            }
            let amount = self.add_node(&Node::Const(value));
            if self.replace(owner, &Node::Bin(target_op, left, amount)) {
                return true;
            }
        }
        if op == Op::Mul
            && outer > 0
            && u64::try_from(outer).is_ok_and(|value| value.is_power_of_two())
        {
            let shift = self.add_node(&Node::Const(i64::from(outer.trailing_zeros())));
            return self.replace(owner, &Node::Bin(Op::Shl, a, shift));
        }
        false
    }

    pub(crate) fn tropical(&mut self, owner: usize, op: Op, first: usize, second: usize) -> bool {
        if self.algebra != Algebra::Tropical || op != Op::Max {
            return false;
        }
        let lefts = self.classes[self.find(first)].clone();
        let rights = self.classes[self.find(second)].clone();
        for left_node in &lefts {
            let Node::Bin(Op::Add, left_head, left_tail) = *left_node else {
                continue;
            };
            for right_node in &rights {
                let Node::Bin(Op::Add, right_head, right_tail) = *right_node else {
                    continue;
                };
                if self.find(left_head) == self.find(right_head) {
                    let max = self.add_node(&Node::Bin(Op::Max, left_tail, right_tail));
                    let target = self.add_node(&Node::Bin(Op::Add, left_head, max));
                    if self.union(owner, target) {
                        return true;
                    }
                }
                if self.find(left_tail) == self.find(right_tail) {
                    let max = self.add_node(&Node::Bin(Op::Max, left_head, right_head));
                    let target = self.add_node(&Node::Bin(Op::Add, max, left_tail));
                    if self.union(owner, target) {
                        return true;
                    }
                }
                if self.find(left_head) == self.find(right_tail) {
                    let max = self.add_node(&Node::Bin(Op::Max, left_tail, right_head));
                    let target = self.add_node(&Node::Bin(Op::Add, left_head, max));
                    if self.union(owner, target) {
                        return true;
                    }
                }
                if self.find(left_tail) == self.find(right_head) {
                    let max = self.add_node(&Node::Bin(Op::Max, left_head, right_tail));
                    let target = self.add_node(&Node::Bin(Op::Add, max, left_tail));
                    if self.union(owner, target) {
                        return true;
                    }
                }
            }
        }
        false
    }
}
