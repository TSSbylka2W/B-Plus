use crate::platform;

struct ClosureCtx<'a, F> {
    step: &'a F,
}

extern "C" fn closure_step<F: Fn(usize) + Sync>(worker: usize, context: *mut u8) {
    let info = unsafe { &*(context.addr() as *const ClosureCtx<'_, F>) };
    (info.step)(worker);
}

pub fn run_workers<F: Fn(usize) + Sync>(workers: usize, ticks: usize, step: &F) {
    let context = ClosureCtx { step };
    let pointer = (&raw const context).cast_mut().cast::<u8>();
    platform::bsp_run(workers, ticks, pointer, closure_step::<F>);
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_rt_bsp_run(
    workers: usize,
    ticks: usize,
    ctx: *mut u8,
    step_fn: extern "C" fn(usize, *mut u8),
) {
    platform::bsp_run(workers, ticks, ctx, step_fn);
}
