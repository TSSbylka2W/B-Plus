use super::Checker;
use super::borrow_path::BorrowPath;
use crate::ty::Ty;
use bpc_diagnostics::ByteSpan;
use bpc_parser::ast::{Block, Expr};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Debug)]
pub struct VarInfo {
    pub(crate) name: String,
    pub(crate) span: ByteSpan,
    pub(crate) is_global: bool,
}

#[derive(Clone, Debug)]
pub struct TempBorrow {
    pub(crate) path: BorrowPath,
    pub(crate) mutable: bool,
}

#[derive(Default)]
pub struct BorrowState {
    next_id: u32,
    pub(crate) vars: HashMap<u32, VarInfo>,
    pub(crate) origins: HashMap<ByteSpan, BTreeSet<BorrowPath>>,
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

    pub(crate) fn check_place_object(&mut self, object: &Expr) -> Ty {
        let next = self.skip_place_checks.saturating_add(1);
        let saved = std::mem::replace(&mut self.skip_place_checks, next);
        let ty = self.check_expr(object, None);
        self.skip_place_checks = saved;
        ty
    }

    pub(crate) fn set_origins(&mut self, span: ByteSpan, origins: BTreeSet<BorrowPath>) {
        if origins.is_empty() {
            self.borrow.origins.remove(&span);
        } else {
            self.borrow.origins.insert(span, origins);
        }
    }

    pub(crate) fn expr_origins(&self, span: ByteSpan) -> BTreeSet<BorrowPath> {
        self.borrow.origins.get(&span).cloned().unwrap_or_default()
    }

    pub(crate) fn copy_origins(&mut self, from: ByteSpan, to: ByteSpan) {
        let origins = self.expr_origins(from);
        self.set_origins(to, origins);
    }

    fn path_label(&self, path: &BorrowPath) -> String {
        let name = self
            .borrow
            .vars
            .get(&path.root)
            .map_or_else(String::new, |info| info.name.clone());
        path.label(&name)
    }

    fn active_borrows(&self, path: &BorrowPath, pos: u32, for_read: bool) -> (bool, bool) {
        let mut immutable = false;
        let mut mutable = false;
        for scope in &self.env {
            for binding in scope.values() {
                if !binding.origins.iter().any(|origin| origin.conflicts(path)) {
                    continue;
                }
                let Some(info) = self.borrow.vars.get(&binding.id) else {
                    continue;
                };
                let enforced = matches!(&binding.ty, Ty::Ref(_) | Ty::MutRef(_))
                    || matches!(&binding.ty, Ty::Ptr(inner) if self.is_view_type(inner));
                if !enforced {
                    continue;
                }
                let end = self.borrow.last_use.get(&info.name).copied().unwrap_or(0);
                if pos >= end {
                    continue;
                }
                if for_read && matches!(&binding.ty, Ty::Ptr(inner) if self.is_view_type(inner)) {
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
            if temp.path.conflicts(path) {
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
        paths: &BTreeSet<BorrowPath>,
        span: ByteSpan,
    ) {
        for path in paths {
            let (immutable, mutable_existing) = self.active_borrows(path, span.start(), false);
            if mutable_existing || (mutable && immutable) {
                let name = self.path_label(path);
                let kind = if mutable { "mutably" } else { "immutably" };
                self.error(
                    "E0333",
                    format!("cannot borrow `{name}` {kind} because it is already borrowed"),
                    span,
                    "end the conflicting borrow before creating a new one",
                );
            }
        }
        for path in paths {
            self.borrow.temp.push(TempBorrow {
                path: path.clone(),
                mutable,
            });
        }
    }

    pub(crate) fn register_slice_argument(
        &mut self,
        origins: &BTreeSet<BorrowPath>,
        span: ByteSpan,
    ) {
        let mut blocked = Vec::new();
        for path in origins {
            if self.active_borrows(path, span.start(), false).1 {
                blocked.push(self.path_label(path));
            }
        }
        for name in blocked {
            self.error(
                "E0333",
                format!("cannot pass slice of `{name}` while it is mutably borrowed"),
                span,
                "finish the mutable borrow before sharing the slice in the same call",
            );
        }
        for path in origins {
            self.borrow.temp.push(TempBorrow {
                path: path.clone(),
                mutable: false,
            });
        }
    }

    pub(crate) fn check_read_conflict(&mut self, name: &str, span: ByteSpan) {
        let Some(binding) = self.lookup(name) else {
            return;
        };
        let path = BorrowPath::root(binding.id);
        if self.active_borrows(&path, span.start(), true).1 {
            self.error(
                "E0333",
                format!("cannot use `{name}` because it is mutably borrowed"),
                span,
                "finish using the mutable reference before accessing the variable again",
            );
        }
    }

    pub(crate) fn check_read_paths(&mut self, paths: &BTreeSet<BorrowPath>, span: ByteSpan) {
        let mut borrowed = Vec::new();
        for path in paths {
            if self.active_borrows(path, span.start(), true).1 {
                borrowed.push(self.path_label(path));
            }
        }
        for name in borrowed {
            self.error(
                "E0333",
                format!("cannot use `{name}` because it is mutably borrowed"),
                span,
                "finish using the mutable reference before accessing the place again",
            );
        }
    }

    pub(crate) fn check_assign_borrow(&mut self, target: &Expr) {
        let paths = self.place_paths(target);
        if paths.is_empty() {
            return;
        }
        let mut blocked = Vec::new();
        for path in &paths {
            let (immutable, mutable) = self.active_borrows(path, target.span.start(), false);
            if immutable || mutable {
                blocked.push(self.path_label(path));
            }
        }
        for name in blocked {
            self.error(
                "E0333",
                format!("cannot assign to `{name}` because it is borrowed"),
                target.span,
                "end the borrow before assigning to the place",
            );
        }
    }

    pub(crate) fn update_binding_origins(&mut self, name: &str, origins: BTreeSet<BorrowPath>) {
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
        Ty::Ref(_) | Ty::MutRef(_) | Ty::Ptr(_) | Ty::Any | Ty::Named(_) => true,
        Ty::Array { length, element } => length.is_none() || type_may_hold_ref(element),
        _ => false,
    }
}
