use crate::ast::strip;
use crate::egraph_node::{Algebra, Node, Op, eval};
use bpc_parser::ast::{BinaryOp, Expr, ExprKind, Literal};
use std::collections::HashMap;

const MAX_ROUNDS: usize = 128;

#[derive(Clone, Debug, Default)]
pub struct EGraph {
    pub(crate) classes: Vec<Vec<Node>>,
    pub(crate) parent: Vec<usize>,
    hashcons: HashMap<Node, usize>,
    pub(crate) algebra: Algebra,
}

impl EGraph {
    #[must_use]
    pub fn new(algebra: Algebra) -> Self {
        Self {
            algebra,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn class_count(&self) -> usize {
        (0..self.classes.len())
            .filter(|id| self.find(*id) == *id)
            .count()
    }

    pub fn add_expr(&mut self, expr: &Expr) -> Option<usize> {
        self.lower(strip(expr))
    }

    fn lower(&mut self, expr: &Expr) -> Option<usize> {
        match &expr.kind {
            ExprKind::Literal(Literal::Int(text)) => {
                let value = text.parse::<i64>().ok()?;
                Some(self.add_node(&Node::Const(value)))
            }
            ExprKind::Identifier(name) => Some(self.add_node(&Node::Var(name.clone()))),
            ExprKind::Paren(inner) => self.lower(inner),
            ExprKind::Unary {
                op: bpc_parser::ast::UnaryOp::Negate,
                operand,
            } => {
                let inner = self.lower(operand)?;
                let zero = self.add_node(&Node::Const(0));
                Some(self.add_node(&Node::Bin(Op::Sub, zero, inner)))
            }
            ExprKind::Binary { op, left, right } => {
                let a = self.lower(left)?;
                let b = self.lower(right)?;
                let mapped = self.binary_op(*op)?;
                Some(self.add_node(&Node::Bin(mapped, a, b)))
            }
            ExprKind::Call { callee, args } if args.len() == 2 => {
                let ExprKind::Identifier(name) = &strip(callee).kind else {
                    return None;
                };
                let a = self.lower(&args[0])?;
                let b = self.lower(&args[1])?;
                let op = match name.as_str() {
                    "max_i64" => Op::Max,
                    "min_i64" => Op::Min,
                    _ => return None,
                };
                Some(self.add_node(&Node::Bin(op, a, b)))
            }
            _ => None,
        }
    }

    fn binary_op(&self, op: BinaryOp) -> Option<Op> {
        let tropical = self.algebra == Algebra::Tropical;
        Some(match op {
            BinaryOp::Add if tropical => Op::Max,
            BinaryOp::Multiply if tropical => Op::Add,
            BinaryOp::Add => Op::Add,
            BinaryOp::Subtract => Op::Sub,
            BinaryOp::Multiply => Op::Mul,
            BinaryOp::BitAnd => Op::And,
            BinaryOp::BitOr => Op::Or,
            BinaryOp::BitXor => Op::Xor,
            BinaryOp::ShiftLeft => Op::Shl,
            BinaryOp::ShiftRight => Op::Shr,
            _ => return None,
        })
    }

    pub(crate) fn find(&self, mut id: usize) -> usize {
        while self
            .parent
            .get(id)
            .copied()
            .is_some_and(|parent| parent != id)
        {
            id = self.parent[id];
        }
        id
    }

    pub(crate) fn add_node(&mut self, node: &Node) -> usize {
        let node = node.canonical(|child| self.find(child));
        if let Some(id) = self.hashcons.get(&node).copied() {
            return self.find(id);
        }
        let id = self.classes.len();
        self.classes.push(vec![node.clone()]);
        self.parent.push(id);
        self.hashcons.insert(node, id);
        id
    }

    pub(crate) fn union(&mut self, first: usize, second: usize) -> bool {
        let a = self.find(first);
        let b = self.find(second);
        if a == b {
            return false;
        }
        let moved = std::mem::take(&mut self.classes[b]);
        self.classes[a].extend(moved);
        self.parent[b] = a;
        true
    }

    fn rebuild(&mut self) {
        for id in 0..self.parent.len() {
            self.parent[id] = self.find(id);
        }
        self.hashcons.clear();
        for id in 0..self.classes.len() {
            if self.find(id) != id {
                self.classes[id].clear();
                continue;
            }
            let nodes: Vec<Node> = self.classes[id]
                .iter()
                .map(|node| node.canonical(|child| self.find(child)))
                .collect();
            self.classes[id] = nodes;
            for node in self.classes[id].clone() {
                self.hashcons.entry(node).or_insert(id);
            }
        }
    }

    pub fn saturate(&mut self) {
        for _ in 0..MAX_ROUNDS {
            self.rebuild();
            let snapshot: Vec<(usize, Node)> = (0..self.classes.len())
                .filter(|id| self.find(*id) == *id)
                .flat_map(|id| self.classes[id].iter().cloned().map(move |node| (id, node)))
                .collect();
            let mut changed = false;
            for (owner, node) in snapshot {
                changed |= self.rewrite(owner, &node);
            }
            if !changed {
                break;
            }
        }
        self.rebuild();
    }

    pub(crate) fn class_const(&self, id: usize) -> Option<i64> {
        self.classes[self.find(id)]
            .iter()
            .find_map(|node| match node {
                Node::Const(value) => Some(*value),
                _ => None,
            })
    }

    pub(crate) fn replace(&mut self, owner: usize, node: &Node) -> bool {
        let id = self.add_node(node);
        self.union(owner, id)
    }

    fn rewrite(&mut self, owner: usize, node: &Node) -> bool {
        let Node::Bin(op, a, b) = *node else {
            return false;
        };
        let ca = self.class_const(a);
        let cb = self.class_const(b);
        if let (Some(x), Some(y)) = (ca, cb)
            && let Some(value) = eval(op, x, y)
        {
            let target = self.add_node(&Node::Const(value));
            if self.union(owner, target) {
                return true;
            }
        }
        if self.identities(owner, op, a, b, ca, cb) {
            return true;
        }
        if self.collapse(owner, op, a, b, ca, cb) {
            return true;
        }
        self.algebra == Algebra::Tropical && self.tropical(owner, op, a, b)
    }
}

#[must_use]
pub fn optimize_expr(expr: &Expr, algebra: Algebra) -> Option<(Expr, u32)> {
    let mut graph = EGraph::new(algebra);
    let id = graph.add_expr(expr)?;
    graph.saturate();
    graph.extract(id)
}
