use crate::layout::LayoutEngine;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::Expr;
use std::collections::HashMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckedProgram {
    types: HashMap<ByteSpan, Ty>,
    coerced: HashMap<ByteSpan, Ty>,
    layouts: LayoutEngine,
}

impl CheckedProgram {
    pub(crate) fn new(
        types: HashMap<ByteSpan, Ty>,
        coerced: HashMap<ByteSpan, Ty>,
        layouts: LayoutEngine,
    ) -> Self {
        Self {
            types,
            coerced,
            layouts,
        }
    }

    pub fn layouts(&self) -> &LayoutEngine {
        &self.layouts
    }

    pub fn ty_of(&self, span: ByteSpan) -> Option<&Ty> {
        self.types.get(&span)
    }

    pub fn ty_of_expr(&self, expr: &Expr) -> Option<&Ty> {
        self.types.get(&expr.span)
    }

    pub fn coerced_type(&self, span: ByteSpan) -> Option<&Ty> {
        self.coerced.get(&span)
    }

    pub fn len(&self) -> usize {
        self.types.len()
    }

    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }
}
