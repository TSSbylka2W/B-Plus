use super::unix::{alloc, free};
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

unsafe extern "C" {
    fn sched_yield() -> i32;
    fn pthread_create(
        thread: *mut usize,
        attributes: *const c_void,
        start: extern "C" fn(*mut c_void) -> *mut c_void,
        parameter: *mut c_void,
    ) -> i32;
    fn pthread_join(thread: usize, result: *mut *mut c_void) -> i32;
}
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
            return;
        }
        while self.generation.load(Ordering::Acquire) == expected {
            core::hint::spin_loop();
            let _ = unsafe { sched_yield() };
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

extern "C" fn worker_main(parameter: *mut c_void) -> *mut c_void {
    let info = unsafe { &*parameter.cast::<WorkerCtx>() };
    let barrier = unsafe { &*info.barrier };
    for _ in 0..info.ticks {
        let expected = barrier.current();
        (info.step)(info.worker, info.context);
        barrier.wait(expected, info.workers);
    }
    ptr::null_mut()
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
    let Some(thread_bytes) = workers.checked_mul(core::mem::size_of::<usize>()) else {
        return;
    };
    let contexts =
        ptr::with_exposed_provenance_mut::<WorkerCtx>(alloc(ctx_bytes, true).expose_provenance());
    let threads =
        ptr::with_exposed_provenance_mut::<usize>(alloc(thread_bytes, true).expose_provenance());
    if contexts.is_null() || threads.is_null() {
        free(contexts.cast::<u8>());
        free(threads.cast::<u8>());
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
        let mut thread = 0_usize;
        let rc = unsafe { pthread_create(&raw mut thread, ptr::null(), worker_main, slot.cast()) };
        if rc != 0 {
            break;
        }
        unsafe {
            threads.wrapping_add(started).write(thread);
        }
        started += 1;
    }
    for index in 0..started {
        let thread = unsafe { threads.wrapping_add(index).read() };
        unsafe {
            pthread_join(thread, ptr::null_mut());
        }
    }
    free(contexts.cast::<u8>());
    free(threads.cast::<u8>());
}
