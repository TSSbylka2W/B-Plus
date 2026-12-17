use super::borrow_path::BorrowPath;
use super::{Binding, Checker};
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{LetKeyword, LetStmt};
use std::collections::BTreeSet;

impl Checker<'_> {
    pub(crate) fn bind(&mut self, name: &str, ty: Ty, mutable: bool) {
        self.bind_with_mut_fix(name, ty, mutable, None);
    }

    pub(crate) fn bind_let(
        &mut self,
        name: &str,
        ty: Ty,
        mutable: bool,
        keyword: LetKeyword,
        keyword_span: ByteSpan,
    ) {
        let fix_at = if !mutable && keyword == LetKeyword::Let {
            Some(keyword_span.end())
        } else {
            None
        };
        let span = ByteSpan::saturating_new(keyword_span.start(), keyword_span.end());
        self.bind_with_mut_fix_at(name, ty, mutable, fix_at, span, BTreeSet::new());
    }

    pub(crate) fn bind_let_at(
        &mut self,
        let_stmt: &LetStmt,
        ty: Ty,
        span: ByteSpan,
        origins: BTreeSet<BorrowPath>,
    ) {
        let fix_at = if !let_stmt.mutable && let_stmt.keyword == LetKeyword::Let {
            Some(let_stmt.keyword_span.end())
        } else {
            None
        };
        self.bind_with_mut_fix_at(&let_stmt.name, ty, let_stmt.mutable, fix_at, span, origins);
    }

    fn bind_with_mut_fix(&mut self, name: &str, ty: Ty, mutable: bool, fix_at: Option<u32>) {
        let origins = BTreeSet::new();
        let span = ByteSpan::saturating_new(0, 0);
        self.bind_with_mut_fix_at(name, ty, mutable, fix_at, span, origins);
    }

    fn bind_with_mut_fix_at(
        &mut self,
        name: &str,
        ty: Ty,
        mutable: bool,
        fix_at: Option<u32>,
        span: ByteSpan,
        origins: BTreeSet<BorrowPath>,
    ) {
        let id = self.borrow_alloc_var(name, span, self.declaring_global);
        if let Some(scope) = self.env.last_mut() {
            scope.insert(
                name.to_owned(),
                Binding {
                    ty,
                    mutable,
                    mutable_fix_at: fix_at,
                    id,
                    origins,
                },
            );
        }
    }
}
