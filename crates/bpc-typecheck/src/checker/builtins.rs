use super::Checker;
use crate::ty::{IntKind, Ty};

impl Checker<'_> {
    fn bind_fn(&mut self, name: &str, params: Vec<Ty>, ret: Ty) {
        let ty = Ty::Fn {
            params,
            ret: Box::new(ret),
        };
        self.bind(name, ty, false);
    }

    pub(crate) fn declare_builtins(&mut self) {
        self.declare_core_builtins();
        self.declare_net_builtins();
        self.declare_io_builtins();
        self.declare_memory_builtins();
        self.declare_ffi_builtins();
    }

    fn declare_core_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        let any = Ty::Any;
        self.bind_fn("print", vec![Ty::String], Ty::Void);
        self.bind_fn("print_i64", vec![i64_ty.clone()], Ty::Void);
        self.bind_fn("print_bool", vec![Ty::Bool], Ty::Void);
        self.bind_fn("len", vec![any], i64_ty.clone());
        self.bind_fn("strlen", vec![Ty::String], i64_ty.clone());
        self.bind_fn("strcmp", vec![Ty::String, Ty::String], i64_ty.clone());
        self.bind_fn("abs_i64", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("read_i64", Vec::new(), i64_ty.clone());
        self.bind_fn(
            "min_i64",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "max_i64",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "mem_find_header_end",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty,
        );
    }

    fn declare_net_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        let any = Ty::Any;
        self.bind_fn("net_tcp_listen", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("net_tcp_accept", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("net_tcp_connect", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn(
            "net_tcp_connect_timeout",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "net_send",
            vec![i64_ty.clone(), any.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "net_recv",
            vec![i64_ty.clone(), any.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("net_close", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn(
            "net_set_timeout",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("net_udp_bind", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("net_local_port", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn(
            "net_udp_send_to",
            vec![i64_ty.clone(), any.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "net_udp_recv_from",
            vec![i64_ty.clone(), any.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "net_set_nonblocking",
            vec![i64_ty.clone(), any],
            i64_ty.clone(),
        );
        self.bind_fn("net_iocp_create", Vec::new(), i64_ty.clone());
        self.bind_fn(
            "net_iocp_associate",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "net_iocp_recv",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "net_iocp_send",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "net_iocp_wait",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("io_uring_create", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn(
            "io_uring_recv",
            vec![
                i64_ty.clone(),
                i64_ty.clone(),
                i64_ty.clone(),
                i64_ty.clone(),
            ],
            i64_ty.clone(),
        );
        self.bind_fn(
            "io_uring_send",
            vec![
                i64_ty.clone(),
                i64_ty.clone(),
                i64_ty.clone(),
                i64_ty.clone(),
            ],
            i64_ty.clone(),
        );
        self.bind_fn(
            "io_uring_wait",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("io_uring_close", vec![i64_ty.clone()], i64_ty);
    }

    fn declare_io_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        self.bind_fn(
            "file_open",
            vec![Ty::String, i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "file_read",
            vec![i64_ty.clone(), Ty::Any, i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "file_write",
            vec![i64_ty.clone(), Ty::Any, i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("file_close", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("file_size", vec![Ty::String], i64_ty.clone());
        self.bind_fn("file_exists", vec![Ty::String], Ty::Bool);
        self.bind_fn("file_remove", vec![Ty::String], i64_ty.clone());
        self.bind_fn("read_file", vec![Ty::String], Ty::String);
        self.bind_fn("write_file", vec![Ty::String, Ty::String], i64_ty.clone());
        self.bind_fn("append_file", vec![Ty::String, Ty::String], i64_ty);
    }

    fn declare_memory_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        self.bind_fn(
            "__bpc_arena_alloc",
            vec![Ty::Any, Ty::Any, i64_ty.clone(), i64_ty.clone()],
            Ty::Ptr(Box::new(Ty::Int(IntKind::U8))),
        );
        self.bind_fn("mem_alloc", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("mem_alloc_zeroed", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("mem_free", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn(
            "mem_free_secret",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("mem_mark_secret", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn(
            "mem_const_eq",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            Ty::Bool,
        );
        self.bind_fn(
            "mem_copy",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "mem_set",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "mem_read_u8",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "mem_write_u8",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "mem_read_i64",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "mem_write_i64",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("str_concat", vec![Ty::String, Ty::String], Ty::String);
        self.bind_fn("i64_to_string", vec![i64_ty], Ty::String);
    }

    fn declare_ffi_builtins(&mut self) {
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
        self.bind_fn("atomic_load", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn(
            "atomic_store",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "atomic_add",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "atomic_cas",
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("atomic_fence", Vec::new(), Ty::Void);
        self.bind_fn("mutex_lock", vec![i64_ty.clone()], Ty::Void);
        self.bind_fn("mutex_unlock", vec![i64_ty], Ty::Void);
        self.bind_fn("assert", vec![Ty::Bool], Ty::Void);
        self.bind_fn("cap_net", Vec::new(), Ty::Any);
        self.bind_fn("cap_fs", Vec::new(), Ty::Any);
        self.bind_fn("cap_global", Vec::new(), Ty::Any);
        self.bind_fn("cap_ffi", Vec::new(), Ty::Any);
    }
}
