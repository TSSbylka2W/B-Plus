use super::effects::{ALLOC, FFI, GLOBAL, IO};

pub(super) fn is_builtin(name: &str) -> bool {
    builtin_effects(name) != 0
        || matches!(
            name,
            "len"
                | "sanitize_string"
                | "sanitize_i64"
                | "strlen"
                | "read_line"
                | "strcmp"
                | "abs_i64"
                | "min_i64"
                | "max_i64"
                | "__builtin_checked_add_i64"
                | "__builtin_checked_add_i64_ok"
                | "__builtin_checked_mul_i64"
                | "__builtin_checked_mul_i64_ok"
                | "__builtin_saturating_add_i64"
                | "__builtin_saturating_mul_i64"
                | "mem_const_eq"
                | "secret_eq_ct"
                | "mem_eq_secret"
                | "taint_slice_checked"
                | "nonce_consume"
                | "mem_find_pattern"
                | "str_find_byte"
                | "mem_checksum32"
                | "scan_eq"
                | "shuffle_lut"
                | "mem_copy"
                | "mem_set"
                | "mem_read_u8"
                | "mem_write_u8"
                | "mem_read_i64"
                | "mem_write_i64"
                | "mem_free"
                | "mem_free_secret"
                | "mem_mark_secret"
                | "atomic_load"
                | "atomic_store"
                | "atomic_add"
                | "atomic_cas"
                | "atomic_fence"
                | "cpu_pause"
                | "mutex_lock"
                | "mutex_unlock"
                | "mutex_rank"
                | "futex_wait"
                | "futex_wake"
                | "assert"
                | "mmap_open"
                | "mmap_close"
                | "bsp_run"
        )
}

pub(super) fn builtin_guard_impure(name: &str) -> bool {
    builtin_effects(name) != 0
        || matches!(
            name,
            "mem_free"
                | "mem_free_secret"
                | "mem_mark_secret"
                | "mem_copy"
                | "mem_set"
                | "mem_write_u8"
                | "mem_write_i64"
                | "atomic_store"
                | "atomic_add"
                | "atomic_cas"
                | "atomic_fence"
                | "mutex_lock"
                | "mutex_unlock"
                | "mutex_rank"
                | "futex_wait"
                | "futex_wake"
                | "assert"
                | "mmap_open"
                | "mmap_close"
                | "bsp_run"
                | "proc_exec_capture"
        )
}

pub(super) fn builtin_effects(name: &str) -> u8 {
    if matches!(
        name,
        "mem_alloc"
            | "mem_alloc_zeroed"
            | "__bpc_arena_alloc"
            | "str_concat"
            | "i64_to_string"
            | "thread_spawn"
    ) {
        return ALLOC;
    }
    if matches!(name, "dll_open" | "dll_sym" | "c_call") {
        return FFI | IO;
    }
    if name.starts_with("print")
        || name == "read_i64"
        || name == "read_line"
        || name.starts_with("file_")
        || matches!(
            name,
            "read_file" | "write_file" | "append_file" | "mmap_open" | "mmap_close"
        )
        || name.starts_with("net_")
        || name.starts_with("raw_net_")
        || name.starts_with("af_xdp_")
        || name.starts_with("rio_")
        || name == "pin_current_thread"
        || name == "monotonic_ms"
        || name == "csprng_fill"
        || name.starts_with("io_uring_")
        || name.starts_with("proc_")
        || name.starts_with("mmio_")
        || matches!(
            name,
            "thread_join"
                | "bsp_run"
                | "cli"
                | "sti"
                | "hlt"
                | "iretq"
                | "inb"
                | "outb"
                | "lgdt"
                | "lidt"
                | "read_cr0"
                | "read_cr3"
                | "read_cr4"
                | "write_cr0"
                | "write_cr3"
                | "write_cr4"
        )
    {
        return IO;
    }
    if matches!(name, "cap_global") {
        return GLOBAL;
    }
    0
}
