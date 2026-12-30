use crate::platform;

pub fn available_parallelism() -> i64 {
    let detected = platform_parallelism();
    i64::try_from(detected.max(1)).unwrap_or(1)
}

#[cfg(windows)]
fn platform_parallelism() -> usize {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetActiveProcessorCount(group: u32) -> u32;
    }
    let count = unsafe { GetActiveProcessorCount(0xFFFF) };
    usize::try_from(count).unwrap_or(1)
}

#[cfg(target_os = "linux")]
fn platform_parallelism() -> usize {
    unsafe extern "C" {
        fn sched_getaffinity(pid: i32, size: usize, mask: *mut u64) -> i64;
    }
    let mut words = [0_u64; 16];
    let size = core::mem::size_of_val(&words);
    let result = unsafe { sched_getaffinity(0, size, words.as_mut_ptr()) };
    if result != 0 {
        return 1;
    }
    words.iter().map(|word| word.count_ones() as usize).sum()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn platform_parallelism() -> usize {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_rt_available_parallelism() -> i64 {
    available_parallelism()
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_c_available_parallelism() -> i64 {
    available_parallelism()
}

fn align16(raw: *mut u8) -> *mut u8 {
    let address = raw.addr();
    let aligned = address.wrapping_add(15) & !15;
    aligned as *mut u8
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_rt_parallel_batch(
    count: i64,
    workers: i64,
    shared: *mut u8,
    scratch_bytes: i64,
    step: extern "C" fn(i64, *mut u8, *mut u8) -> i64,
) -> i64 {
    let count = usize::try_from(count).unwrap_or(0);
    let workers = if workers <= 0 {
        usize::try_from(available_parallelism()).unwrap_or(1)
    } else {
        usize::try_from(workers).unwrap_or(1)
    }
    .clamp(1, 4096);
    let Ok(scratch_bytes) = usize::try_from(scratch_bytes) else {
        return 0;
    };
    if scratch_bytes < 8 {
        return 0;
    }
    let Some(aligned) = scratch_bytes.checked_add(15).map(|bytes| bytes & !15) else {
        return 0;
    };
    let Some(request) = aligned.checked_add(16) else {
        return 0;
    };
    let mut total = 0_i64;
    for worker in 0..workers {
        let start = count.saturating_mul(worker) / workers;
        let end = count.saturating_mul(worker + 1) / workers;
        if start >= end {
            continue;
        }
        let raw = platform::alloc(request, true);
        if raw.is_null() {
            return 0;
        }
        let base = align16(raw);
        for item in start..end {
            let encoded = i64::try_from(base as usize)
                .unwrap_or(i64::MAX)
                .to_le_bytes();
            unsafe {
                core::ptr::copy_nonoverlapping(encoded.as_ptr(), base, 8);
            }
            let index = i64::try_from(item).unwrap_or(i64::MAX);
            let value = step(index, shared, base);
            total = total.wrapping_add(value);
        }
        platform::free(raw);
    }
    total
}
