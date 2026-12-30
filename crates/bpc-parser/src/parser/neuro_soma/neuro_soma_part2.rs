use super::{Expr, Stmt, StmtKind, LetStmt, LetKeyword};
pub fn make_let(name: &str, init: Expr, span: bpc_diagnostics::ByteSpan) -> Stmt {
    Stmt::new(
        StmtKind::Let(LetStmt {
            keyword: LetKeyword::Let,
            keyword_span: span,
            mutable: false,
            name: name.to_owned(),
            ty: None,
            init: Some(init),
        }),
        span,
    )
}
