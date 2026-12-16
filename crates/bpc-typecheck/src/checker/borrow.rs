use super::Checker;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr, ExprKind, UnaryOp};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Debug)]
pub struct VarInfo {
    pub(crate) name: String,
    pub(crate) span: ByteSpan,
    pub(crate) is_global: bool,
}

#[derive(Clone, Debug)]
pub struct TempBorrow {
    pub(crate) root: u32,
    pub(crate) mutable: bool,
}

#[derive(Default)]
pub struct BorrowState {
    next_id: u32,
    pub(crate) vars: HashMap<u32, VarInfo>,
    pub(crate) origins: HashMap<ByteSpan, BTreeSet<u32>>,
    pub(crate) temp: Vec<TempBorrow>,
    pub(crate) last_use: HashMap<String, u32>,
}

impl Checker<'_> {
    pub(crate) fn borrow_alloc_var(&mut self, name: &str, span: ByteSpan, is_global: bool) -> u32 {
        let id = self.borrow.next_id;
        self.borrow.next_id += 1;
        self.borrow.vars.insert(
            id,
            VarInfo {
                name: name.to_owned(),
                span,
                is_global,
            },
        );
        if let Some(scope) = self.borrow_scopes.last_mut() {
            scope.push(id);
        }
        id
    }

    pub(crate) fn begin_function_borrow(&mut self, block: &Block) {
        self.borrow.temp.clear();
        self.borrow.origins.clear();
        self.borrow.last_use = super::borrow_scan::scan_last_uses(block);
    }

    pub(crate) fn clear_temp_borrows(&mut self) {
        self.borrow.temp.clear();
    }

    pub(crate) fn set_origins(&mut self, span: ByteSpan, origins: BTreeSet<u32>) {
        if origins.is_empty() {
            self.borrow.origins.remove(&span);
        } else {
            self.borrow.origins.insert(span, origins);
        }
    }

    pub(crate) fn expr_origins(&self, span: ByteSpan) -> BTreeSet<u32> {
        self.borrow.origins.get(&span).cloned().unwrap_or_default()
    }

    pub(crate) fn copy_origins(&mut self, from: ByteSpan, to: ByteSpan) {
        let origins = self.expr_origins(from);
        self.set_origins(to, origins);
    }

    pub(crate) fn place_roots(&self, expr: &Expr) -> BTreeSet<u32> {
        let mut roots = BTreeSet::new();
        match &expr.kind {
            ExprKind::Identifier(name) => {
                if let Some(binding) = self.lookup(name) {
                    roots.insert(binding.id);
                }
            }
            ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => {
                roots.extend(self.place_roots(object));
            }
            ExprKind::Paren(inner) | ExprKind::Try(inner) => roots.extend(self.place_roots(inner)),
            ExprKind::Unary {
                op: UnaryOp::Dereference,
                operand,
            } => roots.extend(self.expr_origins(operand.span)),
            _ => {}
        }
        roots
    }

    fn active_borrows(&self, root: u32, pos: u32) -> (bool, bool) {
        let mut immutable = false;
        let mut mutable = false;
        for scope in &self.env {
            for binding in scope.values() {
                if !binding.origins.contains(&root) {
                    continue;
                }
                let Some(info) = self.borrow.vars.get(&binding.id) else {
                    continue;
                };
                let end = self.borrow.last_use.get(&info.name).copied().unwrap_or(0);
                if pos >= end {
                    continue;
                }
                if matches!(binding.ty, Ty::Ref(_)) {
                    immutable = true;
                } else {
                    mutable = true;
                }
            }
        }
        for temp in &self.borrow.temp {
            if temp.root == root {
                if temp.mutable {
                    mutable = true;
                } else {
                    immutable = true;
                }
            }
        }
        (immutable, mutable)
    }

    pub(crate) fn register_borrow_creation(
        &mut self,
        mutable: bool,
        roots: &BTreeSet<u32>,
        span: ByteSpan,
    ) {
        for &root in roots {
            let (immutable, mutable_existing) = self.active_borrows(root, span.start());
            if mutable_existing || (mutable && immutable) {
                let name = self
                    .borrow
                    .vars
                    .get(&root)
                    .map_or_default(|info| info.name.clone());
                let kind = if mutable { "mutably" } else { "immutably" };
                self.error(
                    "E0333",
                    format!("cannot borrow `{name}` {kind} because it is already borrowed"),
                    span,
                    "end the conflicting borrow before creating a new one",
                );
            }
        }
        for &root in roots {
            self.borrow.temp.push(TempBorrow { root, mutable });
        }
    }

    pub(crate) fn check_read_conflict(&mut self, name: &str, span: ByteSpan) {
        let Some(binding) = self.lookup(name) else {
            return;
        };
        let (_, mutable) = self.active_borrows(binding.id, span.start());
        if mutable {
            self.error(
                "E0333",
                format!("cannot use `{name}` because it is mutably borrowed"),
                span,
                "finish using the mutable reference before accessing the variable again",
            );
        }
    }

    pub(crate) fn check_assign_borrow(&mut self, target: &Expr) {
        let Some(root) = self.assign_root(target) else {
            return;
        };
        let (immutable, mutable) = self.active_borrows(root, target.span.start());
        if immutable || mutable {
            let name = self
                .borrow
                .vars
                .get(&root)
                .map_or_default(|info| info.name.clone());
            self.error(
                "E0333",
                format!("cannot assign to `{name}` because it is borrowed"),
                target.span,
                "end the borrow before assigning to the variable",
            );
        }
    }

    fn assign_root(&self, expr: &Expr) -> Option<u32> {
        match &expr.kind {
            ExprKind::Identifier(name) => self.lookup(name).map(|binding| binding.id),
            ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => {
                self.assign_root(object)
            }
            ExprKind::Paren(inner) => self.assign_root(inner),
            _ => None,
        }
    }

    pub(crate) fn update_binding_origins(&mut self, name: &str, origins: BTreeSet<u32>) {
        for scope in self.env.iter_mut().rev() {
            if let Some(binding) = scope.get_mut(name) {
                binding.origins = origins;
                return;
            }
        }
    }
}

pub(super) fn type_may_hold_ref(ty: &Ty) -> bool {
    match ty {
        Ty::Ref(_) | Ty::MutRef(_) | Ty::Any | Ty::Named(_) => true,
        Ty::Array { element, .. } => type_may_hold_ref(element),
        _ => false,
    }
}
