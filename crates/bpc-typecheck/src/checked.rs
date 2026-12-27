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
    named_call_order: HashMap<ByteSpan, Vec<usize>>,
}

impl CheckedProgram {
    pub(crate) fn new(
        types: HashMap<ByteSpan, Ty>,
        coerced: HashMap<ByteSpan, Ty>,
        layouts: LayoutEngine,
        named_call_order: HashMap<ByteSpan, Vec<usize>>,
    ) -> Self {
        Self {
            types,
            coerced,
            layouts,
            named_call_order,
        }
    }

    pub fn layouts(&self) -> &LayoutEngine {
        &self.layouts
    }

    pub fn named_call_order(&self, span: ByteSpan) -> Option<&[usize]> {
        self.named_call_order.get(&span).map(Vec::as_slice)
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
