use super::Checker;
use crate::ty::{IntKind, Ty};

impl Checker<'_> {
    pub(super) fn declare_gpu_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        for name in [
            "gpu_global_id",
            "gpu_thread_x",
            "gpu_thread_y",
            "gpu_thread_z",
            "gpu_block_x",
            "gpu_block_y",
            "gpu_block_z",
            "gpu_block_dim_x",
            "gpu_block_dim_y",
            "gpu_block_dim_z",
            "gpu_grid_dim_x",
            "gpu_grid_dim_y",
            "gpu_grid_dim_z",
            "gpu_shared_base",
            "gpu_clock",
        ] {
            self.bind_fn(name, Vec::new(), i64_ty.clone());
        }
        self.bind_fn("gpu_barrier", Vec::new(), Ty::Void);
        for name in [
            "gpu_sqrt",
            "gpu_rsqrt",
            "gpu_exp2",
            "gpu_log2",
            "gpu_sin",
            "gpu_cos",
            "gpu_tanh",
            "gpu_rcp",
            "gpu_floor",
            "gpu_abs",
        ] {
            self.bind_fn(name, vec![Ty::F32], Ty::F32);
        }
        self.bind_same(
            &["gpu_min", "gpu_max"],
            vec![Ty::F32, Ty::F32],
            Ty::F32,
        );
        self.bind_fn("gpu_fma", vec![Ty::F32, Ty::F32, Ty::F32], Ty::F32);
        self.bind_fn("gpu_popc", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn(
            "gpu_dp4a",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "gpu_atomic_add_i64",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "gpu_atomic_add_f32",
            vec![i64_ty.clone(), Ty::F32],
            Ty::F32,
        );
        self.bind_fn(
            "gpu_atomic_cas_i64",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty,
        );
    }
}
