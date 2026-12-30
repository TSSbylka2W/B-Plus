use super::Checker;
use crate::ty::{IntKind, Ty};

impl Checker<'_> {
    pub(super) fn declare_parallel_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        self.bind_fn("available_parallelism", Vec::new(), i64_ty.clone());
        self.bind_fn(
            "parallel_batch",
            vec![
                i64_ty.clone(),
                i64_ty.clone(),
                Ty::Any,
                i64_ty.clone(),
                Ty::Any,
            ],
            i64_ty,
        );
    }
}
