use super::Checker;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::Expr;
use bpc_resolver::DefId;

impl Checker<'_> {
    pub(crate) fn is_view_def(&self, def: DefId) -> bool {
        self.view_structs.contains(&def)
    }

    pub(crate) fn is_view_type(&self, ty: &Ty) -> bool {
        matches!(ty, Ty::Named(def) if self.is_view_def(*def))
    }

    pub(crate) fn contains_view_value(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Named(def) => self.is_view_def(*def),
            Ty::Array { element, .. } => self.contains_view_value(element),
            _ => false,
        }
    }

    pub(crate) fn tracks_view_origins(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Ptr(inner) => self.is_view_type(inner),
            Ty::Array { element, .. } => self.tracks_view_origins(element),
            _ => false,
        }
    }

    pub(crate) fn reject_view_storage(&mut self, ty: &Ty, span: ByteSpan) {
        if self.contains_view_value(ty) || matches!(ty, Ty::Ptr(inner) if self.is_view_type(inner))
        {
            let name = self.ty_name(ty);
            self.error(
                "E0333",
                format!("view type `{name}` cannot be stored in this location"),
                span,
                "keep view pointers local to the scope that owns their source",
            );
        }
    }

    pub(crate) fn reject_view_value(&mut self, ty: &Ty, span: ByteSpan) {
        if self.contains_view_value(ty) {
            let name = self.ty_name(ty);
            self.error(
                "E0333",
                format!("view struct `{name}` must be accessed through a rooted pointer"),
                span,
                "store and pass view pointers (`*View`) instead of copying view values",
            );
        }
    }

    pub(crate) fn register_view_cast(&mut self, span: ByteSpan, operand: &Expr) {
        let mut place = operand;
        let mut borrowed_by_operand = false;
        loop {
            match &place.kind {
                bpc_parser::ast::ExprKind::Paren(inner) => place = inner,
                bpc_parser::ast::ExprKind::Unary {
                    op:
                        bpc_parser::ast::UnaryOp::Reference | bpc_parser::ast::UnaryOp::MutableReference,
                    operand,
                } => {
                    borrowed_by_operand = true;
                    place = operand;
                }
                _ => break,
            }
        }
        let paths = self.place_paths(place);
        if paths.len() != 1 {
            self.error(
                "E0333",
                "view pointer must be created from a single rooted owner".to_owned(),
                span,
                "cast a variable, field or element rooted in one owner to a view pointer",
            );
            return;
        }
        if !borrowed_by_operand {
            self.register_borrow_creation(true, &paths, span);
        }
        self.set_origins(span, paths);
    }
}
