use crate::error::SysError;

const SYS_IO_URING_SETUP: i64 = 425;

// SAFETY: the declaration matches the Linux syscall ABI used only on x86_64 Linux.
unsafe extern "C" {
    fn syscall(number: i64, ...) -> i64;
}

fn last_error() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

pub fn uring_setup(entries: u32) -> Result<usize, SysError> {
    let mut params = [0_u64; 30];
    // SAFETY: params is a writable 120-byte io_uring_params buffer and the syscall owns it.
    let result = unsafe { syscall(SYS_IO_URING_SETUP, entries, params.as_mut_ptr()) };
    if result < 0 {
        Err(SysError::new("io_uring_setup", last_error()))
    } else {
        usize::try_from(result).map_err(|_| SysError::new("io_uring_setup", 9))
    }
}

pub fn uring_close(fd: usize) {
    let _ = super::unix::close_fd(fd);
}
