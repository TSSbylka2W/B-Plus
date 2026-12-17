use super::Checker;
use crate::const_eval::eval_int;
use bpc_parser::ast::{Expr, ExprKind, UnaryOp};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum PathPart {
    Field(String),
    Index(i128),
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct BorrowPath {
    pub root: u32,
    pub parts: Vec<PathPart>,
}

impl BorrowPath {
    pub fn root(root: u32) -> Self {
        Self {
            root,
            parts: Vec::new(),
        }
    }

    fn with_part(&self, part: PathPart) -> Self {
        let mut parts = self.parts.clone();
        parts.push(part);
        Self {
            root: self.root,
            parts,
        }
    }

    pub fn conflicts(&self, other: &Self) -> bool {
        if self.root != other.root {
            return false;
        }
        let shared = self.parts.len().min(other.parts.len());
        self.parts.get(..shared) == other.parts.get(..shared)
    }

    pub fn label(&self, root_name: &str) -> String {
        let mut label = root_name.to_owned();
        for part in &self.parts {
            match part {
                PathPart::Field(name) => {
                    label.push('.');
                    label.push_str(name);
                }
                PathPart::Index(index) => {
                    label.push('[');
                    label.push_str(&index.to_string());
                    label.push(']');
                }
            }
        }
        label
    }
}

impl Checker<'_> {
    pub(crate) fn place_paths(&self, expr: &Expr) -> BTreeSet<BorrowPath> {
        match &expr.kind {
            ExprKind::Identifier(name) => {
                let mut paths = BTreeSet::new();
                if let Some(binding) = self.lookup(name) {
                    paths.insert(BorrowPath::root(binding.id));
                }
                paths
            }
            ExprKind::Member { object, name } => self
                .place_paths(object)
                .into_iter()
                .map(|path| path.with_part(PathPart::Field(name.clone())))
                .collect(),
            ExprKind::Index { object, index } => {
                let paths = self.place_paths(object);
                let Some(value) = eval_int(index) else {
                    return paths;
                };
                paths
                    .into_iter()
                    .map(|path| path.with_part(PathPart::Index(value)))
                    .collect()
            }
            ExprKind::Paren(inner) | ExprKind::Try(inner) => self.place_paths(inner),
            ExprKind::Unary {
                op: UnaryOp::Dereference,
                operand,
            } => self.expr_origins(operand.span),
            _ => BTreeSet::new(),
        }
    }
}
