pub fn builtin_parameters(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "net_send" | "net_recv" | "net_udp_recv_from" => Some(&["socket", "buffer", "length"]),
        "net_udp_send_to" => Some(&["socket", "buffer", "length", "port"]),
        "net_iocp_associate" => Some(&["iocp", "socket", "completion_key"]),
        "net_iocp_recv" | "net_iocp_send" => Some(&["iocp", "buffer", "length"]),
        "net_iocp_wait" => Some(&["iocp", "kind", "timeout_ms"]),
        "io_uring_recv" | "io_uring_send" => Some(&["ring", "socket", "buffer", "length"]),
        "raw_net_recv" | "raw_net_send" => Some(&["handle", "buffer", "length", "timeout_ms"]),
        "af_xdp_recv" | "af_xdp_send" | "rio_recv" | "rio_send" => {
            Some(&["handle", "buffer", "length", "timeout_ms"])
        }
        "__bpc_arena_alloc" => Some(&["state", "pointer", "size", "align"]),
        "mem_const_eq" | "secret_eq_ct" | "mem_eq_secret" => Some(&["left", "right", "length"]),
        "taint_slice_checked" => Some(&["buffer", "offset", "length", "received"]),
        "mem_find_pattern" => Some(&["text", "text_length", "pattern", "pattern_length"]),
        "str_find_byte" => Some(&["text", "byte_val", "start"]),
        "mem_copy" => Some(&["dst", "src", "len"]),
        "mem_set" => Some(&["dst", "value", "len"]),
        "mem_write_u8" | "mem_write_i64" => Some(&["addr", "offset", "value"]),
        "file_read" | "file_write" => Some(&["fd", "buf", "len"]),
        "bsp_run" => Some(&["workers", "ticks", "context", "step"]),
        "parallel_batch" => Some(&["count", "workers", "shared", "scratch_bytes", "step"]),
        "atomic_cas" | "gpu_atomic_cas_i64" => Some(&["addr", "expected", "desired"]),
        "futex_wait" => Some(&["addr", "expected", "timeout_ms"]),
        "proc_exec_capture" => Some(&["cap", "program", "args", "timeout_ms"]),
        "c_call" => Some(&["function", "argc", "argv"]),
        "gpu_fma" | "gpu_dp4a" => Some(&["a", "b", "c"]),
        "__builtin_checked_add_i64"
        | "__builtin_checked_add_i64_ok"
        | "__builtin_checked_mul_i64"
        | "__builtin_checked_mul_i64_ok"
        | "__builtin_saturating_add_i64"
        | "__builtin_saturating_mul_i64"
        | "checked_add_i64"
        | "checked_mul_i64"
        | "saturating_add_i64"
        | "saturating_mul_i64" => Some(&["a", "b"]),
        _ => None,
    }
}
