pub(super) fn size_arg(name: &str, index: usize) -> bool {
    match name {
        "mem_alloc" | "mem_alloc_zeroed" => index == 0,
        "mem_copy" | "mem_set" | "file_read" | "file_write" | "net_send" | "net_recv"
        | "net_udp_send_to" | "net_udp_recv_from" | "mem_const_eq" => index == 2,
        "io_uring_recv" | "io_uring_send" => index == 3,
        "mem_read_u8" | "mem_read_i64" | "mem_write_u8" | "mem_write_i64" | "mem_free_secret" => {
            index == 1
        }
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
            | "write_file"
            | "append_file"
            | "net_send"
            | "net_recv"
            | "net_close"
            | "net_udp_send_to"
            | "net_udp_recv_from"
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
