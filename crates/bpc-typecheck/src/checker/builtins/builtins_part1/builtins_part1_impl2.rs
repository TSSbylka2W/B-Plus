use super::{Checker, IntKind, Ty};
impl Checker<'_> {
    pub(crate) fn declare_ffi_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        let any = Ty::Any;
        self.bind_fn("dll_open", vec![Ty::String], i64_ty.clone());
        self.bind_fn("dll_sym", vec![i64_ty.clone(), Ty::String], i64_ty.clone());
        self.bind_fn(
            "c_call",
            vec![i64_ty.clone(), any.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("thread_spawn", vec![any.clone(), any], i64_ty.clone());
        self.bind_fn("thread_join", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("func_addr", vec![Ty::Any], i64_ty.clone());
        self.bind_same(&["atomic_load"], vec![i64_ty.clone()], i64_ty.clone());
        self.bind_same(
            &["atomic_store", "atomic_add"],
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "atomic_cas",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("atomic_fence", Vec::new(), Ty::Void);
        self.bind_fn("cpu_pause", Vec::new(), Ty::Void);
        self.bind_same(
            &["mutex_lock", "mutex_unlock"],
            vec![i64_ty.clone()],
            Ty::Void,
        );
        self.bind_fn("mutex_rank", vec![i64_ty.clone(), i64_ty.clone()], Ty::Void);
        self.bind_fn(
            "futex_wait",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "futex_wake",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("assert", vec![Ty::Bool], Ty::Void);
        self.bind_same(
            &["test_clock_set", "test_clock_advance", "test_rng_seed"],
            vec![i64_ty.clone()],
            Ty::Void,
        );
        self.bind_fn("test_clock_now", Vec::new(), i64_ty);
        self.bind_fn("test_fs_reset", Vec::new(), Ty::Void);
        for name in [
            "cap_net",
            "cap_fs",
            "cap_global",
            "cap_ffi",
            "cap_net_raw",
            "cap_net_local",
            "cap_proc",
        ] {
            self.bind_fn(name, Vec::new(), Ty::Any);
        }
        self.declare_hardware_builtins();
    }
}
