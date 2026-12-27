use super::Checker;
use crate::ty::{IntKind, Ty};

impl Checker<'_> {
    pub(super) fn declare_io_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        let string_i64 = vec![Ty::String, i64_ty.clone()];
        self.bind_same(&["file_open"], string_i64, i64_ty.clone());
        let fd_buf_len = vec![i64_ty.clone(), Ty::Any, i64_ty.clone()];
        self.bind_same(&["file_read", "file_write"], fd_buf_len, i64_ty.clone());
        let str_i64 = vec![Ty::String];
        self.bind_same(&["file_close"], vec![i64_ty.clone()], i64_ty.clone());
        self.bind_same(&["file_size"], str_i64.clone(), i64_ty.clone());
        self.bind_fn("file_exists", str_i64.clone(), Ty::Bool);
        self.bind_fn("file_list", str_i64.clone(), Ty::String);
        self.bind_same(&["file_remove", "file_make_dir"], str_i64, i64_ty.clone());
        self.bind_fn("read_file", vec![Ty::String], Ty::String);
        let two_strings = vec![Ty::String, Ty::String];
        self.bind_fn("write_file", two_strings.clone(), i64_ty.clone());
        self.bind_fn(
            "mmap_open",
            vec![Ty::String, i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("mmap_close", vec![i64_ty.clone(), i64_ty.clone()], Ty::Void);
        self.bind_fn(
            "bsp_run",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone(), Ty::Any],
            Ty::Void,
        );
        self.bind_fn("append_file", two_strings, i64_ty.clone());
        self.bind_fn(
            "proc_exec_capture",
            vec![Ty::String, Ty::String, Ty::String, i64_ty],
            Ty::String,
        );
    }
}
