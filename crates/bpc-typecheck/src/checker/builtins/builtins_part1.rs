use super::{Checker, Ty, IntKind};
impl Checker<'_> {
    pub(crate) fn bind_fn(&mut self, name: &str, params: Vec<Ty>, ret: Ty) {
        let ty = Ty::Fn {
            params,
            ret: Box::new(ret),
        };
        self.bind(name, ty, false);
    }

    pub(crate) fn bind_same(&mut self, names: &[&str], params: Vec<Ty>, ret: Ty) {
        let Some((sentinel, prefix)) = names.split_last() else {
            return;
        };
        for name in prefix {
            self.bind_fn(name, params.clone(), ret.clone());
        }
        self.bind_fn(sentinel, params, ret);
    }

    pub(crate) fn declare_builtins(&mut self) {
        self.declare_core_builtins();
        self.declare_net_builtins();
        self.declare_raw_net_builtins();
        self.declare_io_builtins();
        self.declare_parallel_builtins();
        self.declare_simd_builtins();
        self.declare_memory_builtins();
        self.declare_ffi_builtins();
        self.declare_gpu_builtins();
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
        self.bind_fn("ctz_i64", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("read_i64", Vec::new(), i64_ty.clone());
        self.bind_fn("read_line", Vec::new(), Ty::String);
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
            "str_find_byte",
            vec![Ty::String, Ty::Int(IntKind::U8), i64_ty.clone()],
            i64_ty.clone(),
        );
        let checked_pair = vec![i64_ty.clone(), i64_ty.clone()];
        for name in [
            "__builtin_checked_add_i64",
            "__builtin_checked_mul_i64",
            "__builtin_saturating_add_i64",
            "__builtin_saturating_mul_i64",
        ] {
            self.bind_fn(name, checked_pair.clone(), i64_ty.clone());
        }
        self.bind_same(
            &[
                "__builtin_checked_add_i64_ok",
                "__builtin_checked_mul_i64_ok",
            ],
            checked_pair,
            Ty::Bool,
        );
        self.bind_fn(
            "mem_find_header_end",
            vec![Ty::Int(IntKind::I64), Ty::Int(IntKind::I64)],
            Ty::Int(IntKind::I64),
        );
    }

    fn declare_net_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        let any = Ty::Any;
        self.bind_same(
            &[
                "net_tcp_listen",
                "net_tcp_accept",
                "net_tcp_connect",
                "net_close",
                "net_udp_bind",
                "net_local_port",
            ],
            vec![i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_same(
            &["net_tcp_connect_timeout", "net_set_timeout"],
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_same(
            &["net_send", "net_recv", "net_udp_recv_from"],
            vec![i64_ty.clone(), any.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "net_udp_send_to",
            vec![i64_ty.clone(), any.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "net_set_nonblocking",
            vec![i64_ty.clone(), any],
            i64_ty.clone(),
        );
        self.bind_fn("net_iocp_create", Vec::new(), i64_ty.clone());
        let three = vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()];
        self.bind_same(
            &[
                "net_iocp_associate",
                "net_iocp_recv",
                "net_iocp_send",
                "net_iocp_wait",
            ],
            three,
            i64_ty.clone(),
        );
        let four = vec![
            i64_ty.clone(),
            i64_ty.clone(),
            i64_ty.clone(),
            i64_ty.clone(),
        ];
        self.bind_same(&["io_uring_recv", "io_uring_send"], four, i64_ty.clone());
        self.bind_fn("io_uring_create", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn(
            "io_uring_wait",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("io_uring_close", vec![i64_ty], Ty::Int(IntKind::I64));
    }

    fn declare_raw_net_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        let any = Ty::Any;
        self.bind_fn("raw_net_open", vec![i64_ty.clone()], i64_ty.clone());
        let recv = vec![i64_ty.clone(), any.clone(), i64_ty.clone(), i64_ty.clone()];
        self.bind_same(&["raw_net_recv", "raw_net_send"], recv, i64_ty.clone());
        self.bind_fn("raw_net_close", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("csprng_fill", vec![any, i64_ty.clone()], i64_ty.clone());
        self.bind_fn("sanitize_string", vec![Ty::String], Ty::String);
        self.bind_fn("sanitize_i64", vec![i64_ty.clone()], i64_ty);
    }

    fn declare_memory_builtins(&mut self) {
        let i64_ty = Ty::Int(IntKind::I64);
        self.bind_fn(
            "__bpc_arena_alloc",
            vec![Ty::Any, Ty::Any, i64_ty.clone(), i64_ty.clone()],
            Ty::Ptr(Box::new(Ty::Int(IntKind::U8))),
        );
        self.bind_same(
            &[
                "mem_alloc",
                "mem_alloc_zeroed",
                "mem_free",
                "mem_mark_secret",
            ],
            vec![i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "mem_free_secret",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_same(
            &["mem_const_eq", "secret_eq_ct", "mem_eq_secret"],
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            Ty::Bool,
        );
        self.bind_fn(
            "taint_slice_checked",
            vec![Ty::Any, i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "nonce_consume",
            vec![Ty::Any, i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "mem_find_pattern",
            vec![
                i64_ty.clone(),
                i64_ty.clone(),
                i64_ty.clone(),
                i64_ty.clone(),
            ],
            i64_ty.clone(),
        );
        self.bind_fn(
            "mem_checksum32",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_same(
            &["af_xdp_open", "af_xdp_close", "rio_open", "rio_close"],
            vec![i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn(
            "rio_wait",
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_same(
            &["af_xdp_recv", "af_xdp_send", "rio_recv", "rio_send"],
            vec![
                i64_ty.clone(),
                i64_ty.clone(),
                i64_ty.clone(),
                i64_ty.clone(),
            ],
            i64_ty.clone(),
        );
        self.bind_fn("pin_current_thread", vec![i64_ty.clone()], i64_ty.clone());
        self.bind_fn("monotonic_ms", vec![], i64_ty.clone());
        self.bind_same(
            &["mem_copy", "mem_set", "mem_write_u8", "mem_write_i64"],
            vec![i64_ty.clone(), i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_same(
            &["mem_read_u8", "mem_read_i64"],
            vec![i64_ty.clone(), i64_ty.clone()],
            i64_ty.clone(),
        );
        self.bind_fn("str_concat", vec![Ty::String, Ty::String], Ty::String);
        self.bind_fn("i64_to_string", vec![i64_ty], Ty::String);
    }

}
mod builtins_part1_impl2;
