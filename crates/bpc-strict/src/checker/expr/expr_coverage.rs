use bpc_parser::ast::{Literal, Pattern};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Coverage {
    pub(super) wildcard: bool,
    pub(super) variants: BTreeSet<String>,
    pub(super) bools: BTreeSet<bool>,
    pub(super) literals: BTreeSet<String>,
}

impl Coverage {
    pub(super) fn record(&mut self, pattern: &Pattern, unguarded: bool) -> bool {
        if !unguarded {
            return false;
        }
        match pattern {
            Pattern::Wildcard | Pattern::Identifier(_) => {
                self.wildcard = true;
                false
            }
            Pattern::Literal(Literal::Bool(value)) => !self.bools.insert(*value),
            Pattern::Literal(literal) => !self.literals.insert(format!("{literal:?}")),
            Pattern::Path(segments) => match segments.get(1) {
                Some(second) => !self.variants.insert(second.clone()),
                None => false,
            },
            Pattern::Variant { path, fields } => {
                let fresh = match path.get(1) {
                    Some(second) => self.variants.insert(second.clone()),
                    None => false,
                };
                for field in fields {
                    self.record_nested(field);
                }
                !fresh
            }
        }
    }

    fn record_nested(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Literal(Literal::Bool(value)) => {
                self.bools.insert(*value);
            }
            Pattern::Literal(literal) => {
                self.literals.insert(format!("{literal:?}"));
            }
            Pattern::Path(segments) => {
                if let Some(second) = segments.get(1) {
                    self.variants.insert(second.clone());
                }
            }
            Pattern::Variant { path, fields } => {
                if let Some(second) = path.get(1) {
                    self.variants.insert(second.clone());
                }
                for field in fields {
                    self.record_nested(field);
                }
            }
            Pattern::Wildcard | Pattern::Identifier(_) => {}
        }
    }
}
