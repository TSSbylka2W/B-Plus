use crate::error::SysError;

const SYS_IO_URING_SETUP: i64 = 425;
const SYS_IO_URING_ENTER: i64 = 426;
const SYS_IO_URING_REGISTER: i64 = 427;
const SYS_MMAP: i64 = 9;
const SYS_MUNMAP: i64 = 11;
const SYS_CLOSE: i64 = 3;

const PROT_READ_WRITE: u64 = 3;
const MAP_SHARED_POPULATE: u64 = 0x01 | 0x8000;
const EBADF: i32 = 9;
const EINVAL: i32 = 22;
const PARAM_WORDS: usize = 15;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingSetup {
    pub fd: usize,
    pub sq_entries: u32,
    pub cq_entries: u32,
    pub sq_head: u32,
    pub sq_tail: u32,
    pub sq_mask: u32,
    pub sq_array: u32,
    pub cq_head: u32,
    pub cq_tail: u32,
    pub cq_mask: u32,
    pub cqes: u32,
}

fn address_of_usize(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn address_of_pointer<T>(pointer: *const T) -> u64 {
    address_of_usize(pointer as usize)
}

#[cfg(target_arch = "x86_64")]
unsafe fn raw_syscall(
    number: i64,
    first: u64,
    second: u64,
    third: u64,
    fourth: u64,
    fifth: u64,
    sixth: u64,
) -> i64 {
    let result: i64;
    unsafe {
        core::arch::asm!(
            "syscall",
            inlateout("rax") number => result,
            in("rdi") first,
            in("rsi") second,
            in("rdx") third,
            in("r10") fourth,
            in("r8") fifth,
            in("r9") sixth,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    result
}

#[cfg(not(target_arch = "x86_64"))]
unsafe fn raw_syscall(
    number: i64,
    first: u64,
    second: u64,
    third: u64,
    fourth: u64,
    fifth: u64,
    sixth: u64,
) -> i64 {
    unsafe extern "C" {
        fn syscall(number: i64, ...) -> i64;
    }
    unsafe { syscall(number, first, second, third, fourth, fifth, sixth) }
}

fn error_from(operation: &'static str, result: i64) -> SysError {
    let code = i32::try_from(result.saturating_neg()).unwrap_or(EINVAL);
    SysError::new(operation, code)
}

fn parameter_word(words: &[u64; PARAM_WORDS], index: usize, high: bool) -> u32 {
    let word = words.get(index).copied().unwrap_or(0);
    let bits = if high { word >> 32 } else { word & 0xFFFF_FFFF };
    u32::try_from(bits).unwrap_or(0)
}

pub fn uring_setup(entries: u32) -> Result<RingSetup, SysError> {
    let mut params = [0_u64; PARAM_WORDS];
    let params_address = address_of_pointer(params.as_mut_ptr());
    let result = unsafe {
        raw_syscall(
            SYS_IO_URING_SETUP,
            u64::from(entries),
            params_address,
            0,
            0,
            0,
            0,
        )
    };
    if result < 0 {
        return Err(error_from("io_uring_setup", result));
    }
    let fd = usize::try_from(result).map_err(|_| SysError::new("io_uring_setup", EBADF))?;
    Ok(RingSetup {
        fd,
        sq_entries: parameter_word(&params, 0, false),
        cq_entries: parameter_word(&params, 0, true),
        sq_head: parameter_word(&params, 5, false),
        sq_tail: parameter_word(&params, 5, true),
        sq_mask: parameter_word(&params, 6, false),
        sq_array: parameter_word(&params, 8, false),
        cq_head: parameter_word(&params, 10, false),
        cq_tail: parameter_word(&params, 10, true),
        cq_mask: parameter_word(&params, 11, false),
        cqes: parameter_word(&params, 12, true),
    })
}

pub unsafe fn uring_mmap(fd: usize, length: usize, offset: u64) -> Result<*mut u8, SysError> {
    let descriptor = i32::try_from(fd).map_err(|_| SysError::new("mmap", EBADF))?;
    let raw_length = address_of_usize(length);
    let raw_descriptor = u64::try_from(descriptor).unwrap_or(0);
    let result = unsafe {
        raw_syscall(
            SYS_MMAP,
            0,
            raw_length,
            PROT_READ_WRITE,
            MAP_SHARED_POPULATE,
            raw_descriptor,
            offset,
        )
    };
    if result < 0 {
        return Err(error_from("mmap", result));
    }
    let address = usize::try_from(result).map_err(|_| SysError::new("mmap", EINVAL))?;
    Ok(std::ptr::without_provenance_mut::<u8>(address))
}

pub unsafe fn uring_munmap(pointer: *mut u8, length: usize) {
    if pointer.is_null() {
        return;
    }
    unsafe {
        let _ = raw_syscall(
            SYS_MUNMAP,
            address_of_usize(pointer as usize),
            address_of_usize(length),
            0,
            0,
            0,
            0,
        );
    }
}

pub fn uring_enter(
    fd: usize,
    to_submit: u32,
    min_complete: u32,
    flags: u32,
    arg: u64,
    arg_size: u32,
) -> Result<i32, SysError> {
    let descriptor = i32::try_from(fd).map_err(|_| SysError::new("io_uring_enter", EBADF))?;
    let raw_descriptor = u64::try_from(descriptor).unwrap_or(0);
    let result = unsafe {
        raw_syscall(
            SYS_IO_URING_ENTER,
            raw_descriptor,
            u64::from(to_submit),
            u64::from(min_complete),
            u64::from(flags),
            arg,
            u64::from(arg_size),
        )
    };
    if result < 0 {
        return Err(error_from("io_uring_enter", result));
    }
    i32::try_from(result).map_err(|_| SysError::new("io_uring_enter", EINVAL))
}

pub fn uring_register(fd: usize, opcode: u32, arg: u64, nr_args: u32) -> Result<(), SysError> {
    let descriptor = i32::try_from(fd).map_err(|_| SysError::new("io_uring_register", EBADF))?;
    let raw_descriptor = u64::try_from(descriptor).unwrap_or(0);
    let result = unsafe {
        raw_syscall(
            SYS_IO_URING_REGISTER,
            raw_descriptor,
            u64::from(opcode),
            arg,
            u64::from(nr_args),
            0,
            0,
        )
    };
    if result < 0 {
        Err(error_from("io_uring_register", result))
    } else {
        Ok(())
    }
}

pub fn uring_close(fd: usize) {
    let Ok(descriptor) = i32::try_from(fd) else {
        return;
    };
    let raw_descriptor = u64::try_from(descriptor).unwrap_or(0);
    unsafe {
        let _ = raw_syscall(SYS_CLOSE, raw_descriptor, 0, 0, 0, 0, 0);
    }
}
