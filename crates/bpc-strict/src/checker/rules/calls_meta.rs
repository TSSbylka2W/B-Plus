pub(super) fn size_arg(name: &str, index: usize) -> bool {
    match name {
        "mem_alloc" | "mem_alloc_zeroed" => index == 0,
        "mem_copy" | "mem_set" | "file_read" | "file_write" | "net_send" | "net_recv"
        | "net_udp_send_to" | "net_udp_recv_from" | "raw_net_send" | "raw_net_recv"
        | "mem_const_eq" | "secret_eq_ct" | "mem_eq_secret" => index == 2,
        "csprng_fill" | "nonce_consume" | "mem_checksum32" | "mmap_close" => index == 1,
        "taint_slice_checked" => index == 1 || index == 2 || index == 3,
        "mem_find_pattern" => index == 1 || index == 3,
        "io_uring_recv" | "io_uring_send" | "af_xdp_recv" | "af_xdp_send" | "rio_recv"
        | "rio_send" => index == 3,
        "mem_read_u8" | "mem_read_i64" | "mem_write_u8" | "mem_write_i64" | "mem_free_secret" => {
            index == 1
        }
        "bsp_run" => index == 0 || index == 1,
        _ => false,
    }
}

pub(super) fn is_status_builtin(name: &str) -> bool {
    matches!(
        name,
        "file_read"
            | "file_write"
            | "file_close"
            | "file_size"
            | "file_remove"
            | "file_make_dir"
            | "write_file"
            | "append_file"
            | "mmap_open"
            | "net_send"
            | "net_recv"
            | "net_close"
            | "net_udp_send_to"
            | "net_udp_recv_from"
            | "raw_net_open"
            | "raw_net_recv"
            | "raw_net_send"
            | "raw_net_close"
            | "af_xdp_open"
            | "af_xdp_recv"
            | "af_xdp_send"
            | "af_xdp_close"
            | "rio_open"
            | "rio_recv"
            | "rio_send"
            | "rio_wait"
            | "rio_close"
            | "csprng_fill"
            | "taint_slice_checked"
            | "nonce_consume"
            | "net_set_nonblocking"
            | "net_set_timeout"
            | "net_iocp_associate"
            | "net_iocp_recv"
            | "net_iocp_send"
            | "net_iocp_wait"
            | "io_uring_create"
            | "io_uring_recv"
            | "io_uring_send"
            | "io_uring_wait"
            | "io_uring_close"
            | "mem_copy"
            | "mem_set"
            | "mem_write_u8"
            | "mem_write_i64"
    )
}
