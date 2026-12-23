use crate::platform::{
    Handle, alloc, free, join, pause, spawn, trim_working_set, wait_on_address, wake_all,
};
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

const SPIN_LIMIT: usize = 1024;
const IDLE_TRIM_MS: u32 = 5000;

#[repr(align(64))]
struct Barrier {
    count: AtomicUsize,
    generation: AtomicU32,
}

impl Barrier {
    const fn new() -> Self {
        Self {
            count: AtomicUsize::new(0),
            generation: AtomicU32::new(0),
        }
    }

    fn current(&self) -> u32 {
        self.generation.load(Ordering::Acquire)
    }

    fn wait(&self, expected: u32, workers: usize) {
        let arrived = self.count.fetch_add(1, Ordering::AcqRel).saturating_add(1);
        if arrived >= workers.max(1) {
            self.count.store(0, Ordering::Release);
            self.generation
                .store(expected.wrapping_add(1), Ordering::Release);
            wake_all(ptr::addr_of!(self.generation).cast::<u32>());
            return;
        }
        for _ in 0..SPIN_LIMIT {
            if self.generation.load(Ordering::Acquire) != expected {
                return;
            }
            pause();
        }
        let address = ptr::addr_of!(self.generation).cast::<u32>();
        while self.generation.load(Ordering::Acquire) == expected {
            if !wait_on_address(address, expected, IDLE_TRIM_MS) {
                trim_working_set();
            }
        }
    }
}

#[repr(C)]
struct WorkerCtx {
    worker: usize,
    ticks: usize,
    context: *mut u8,
    step: extern "C" fn(usize, *mut u8),
    barrier: *mut Barrier,
    workers: usize,
}

extern "system" fn worker_main(parameter: *mut c_void) -> u32 {
    let info = unsafe { &*parameter.cast::<WorkerCtx>() };
    let barrier = unsafe { &*info.barrier };
    for _ in 0..info.ticks {
        let expected = barrier.current();
        (info.step)(info.worker, info.context);
        barrier.wait(expected, info.workers);
    }
    0
}

pub fn bsp_run(
    workers: usize,
    ticks: usize,
    context: *mut u8,
    step: extern "C" fn(usize, *mut u8),
) {
    if workers == 0 || ticks == 0 {
        return;
    }
    let Some(ctx_bytes) = workers.checked_mul(core::mem::size_of::<WorkerCtx>()) else {
        return;
    };
    let Some(handle_bytes) = workers.checked_mul(core::mem::size_of::<Handle>()) else {
        return;
    };
    let contexts = alloc(ctx_bytes, true).addr() as *mut WorkerCtx;
    let handles = alloc(handle_bytes, true).addr() as *mut Handle;
    if contexts.is_null() || handles.is_null() {
        free(contexts.cast::<u8>());
        free(handles.cast::<u8>());
        return;
    }
    let barrier = Barrier::new();
    let barrier_ptr = (&raw const barrier).cast_mut();
    let mut started = 0_usize;
    for worker in 0..workers {
        let slot = contexts.wrapping_add(worker);
        unsafe {
            slot.write(WorkerCtx {
                worker,
                ticks,
                context,
                step,
                barrier: barrier_ptr,
                workers,
            });
        }
        let handle = spawn(worker_main, slot.cast::<c_void>());
        if handle.is_null() {
            break;
        }
        unsafe {
            handles.wrapping_add(started).write(handle);
        }
        started += 1;
    }
    for index in 0..started {
        let handle = unsafe { handles.wrapping_add(index).read() };
        join(handle);
    }
    free(contexts.cast::<u8>());
    free(handles.cast::<u8>());
}
