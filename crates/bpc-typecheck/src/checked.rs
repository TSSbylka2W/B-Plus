use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::Expr;
use std::collections::HashMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckedProgram {
    types: HashMap<ByteSpan, Ty>,
}

impl CheckedProgram {
    pub(crate) const fn new(types: HashMap<ByteSpan, Ty>) -> Self {
        Self { types }
    }

    pub fn ty_of(&self, span: ByteSpan) -> Option<&Ty> {
        self.types.get(&span)
    }

    pub fn ty_of_expr(&self, expr: &Expr) -> Option<&Ty> {
        self.types.get(&expr.span)
    }

    pub fn len(&self) -> usize {
        self.types.len()
    }

    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }
}
