use crate::error::SysError;
use crate::nvcuda::{KernelArgument, NvCuda};
use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, MutexGuard, OnceLock};

const ELEM_BYTES: usize = 8;
const ENTRY_NAME: &str = "bpc_hybrid_kernel";
const GRID_LIMIT: i64 = 1024;
const GRID_ELEMENTS: i64 = 64;

struct KernelSlot {
    image: Vec<u8>,
    module: usize,
    function: usize,
}

struct ActiveRun {
    stream: usize,
    dev_src: u64,
    dev_dst: u64,
    pinned_src: usize,
    pinned_dst: usize,
    bytes: usize,
    elements: i64,
}

impl ActiveRun {
    const fn empty(bytes: usize, elements: i64) -> Self {
        Self {
            stream: 0,
            dev_src: 0,
            dev_dst: 0,
            pinned_src: 0,
            pinned_dst: 0,
            bytes,
            elements,
        }
    }
}

struct State {
    cuda: Option<NvCuda>,
    kernel: Option<KernelSlot>,
    runs: Vec<Option<ActiveRun>>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn trace_enabled() -> bool {
    std::env::var_os("BPC_HYBRID_TRACE").is_some()
}

fn lock_state() -> Option<MutexGuard<'static, State>> {
    let cell = STATE.get_or_init(|| {
        Mutex::new(State {
            cuda: None,
            kernel: None,
            runs: Vec::new(),
        })
    });
    cell.lock().ok()
}

fn ensure_cuda(cuda: &mut Option<NvCuda>) -> Result<(), SysError> {
    if cuda.is_none() {
        let loaded = NvCuda::load()?;
        loaded.init()?;
        loaded.activate_device(0)?;
        *cuda = Some(loaded);
    }
    Ok(())
}

fn ensure_kernel(
    cuda: &NvCuda,
    slot: &mut Option<KernelSlot>,
    image: &[u8],
) -> Result<*mut c_void, SysError> {
    let stale = slot.as_ref().is_none_or(|entry| entry.image != image);
    if stale {
        let (module, function) = cuda.hybrid_load_kernel(image, ENTRY_NAME)?;
        if let Some(previous) = slot.replace(KernelSlot {
            image: image.to_vec(),
            module: module as usize,
            function: function as usize,
        }) {
            cuda.unload_module(previous.module as *mut c_void);
        }
    }
    slot.as_ref()
        .map(|entry| entry.function as *mut c_void)
        .ok_or_else(|| SysError::new("hybrid_cache", 22))
}

fn release(cuda: &NvCuda, run: &ActiveRun) {
    if run.stream != 0 {
        let _ = cuda.stream_destroy(run.stream as *mut c_void);
    }
    if run.dev_src != 0 {
        let _ = cuda.device_free(run.dev_src);
    }
    if run.dev_dst != 0 {
        let _ = cuda.device_free(run.dev_dst);
    }
    if run.pinned_src != 0 {
        let _ = cuda.host_free_pinned(run.pinned_src as *mut u8);
    }
    if run.pinned_dst != 0 {
        let _ = cuda.host_free_pinned(run.pinned_dst as *mut u8);
    }
}

fn setup_gpu(
    cuda: &NvCuda,
    function: *mut c_void,
    host_src: *const i64,
    run: &mut ActiveRun,
) -> Result<(), SysError> {
    run.pinned_src = cuda.host_alloc_pinned(run.bytes)? as usize;
    run.pinned_dst = cuda.host_alloc_pinned(run.bytes)? as usize;
    run.dev_src = cuda.device_alloc(run.bytes)?;
    run.dev_dst = cuda.device_alloc(run.bytes)?;
    run.stream = cuda.stream_create()? as usize;
    unsafe {
        ptr::copy_nonoverlapping(host_src.cast::<u8>(), run.pinned_src as *mut u8, run.bytes);
    };
    cuda.copy_h2d_async(
        run.dev_src,
        run.pinned_src as *const u8,
        run.bytes,
        run.stream as *mut c_void,
    )?;
    let blocks = (run.elements / GRID_ELEMENTS).clamp(1, GRID_LIMIT);
    let block_dim = u32::try_from(blocks).unwrap_or(1);
    let stride = blocks;
    let arguments = [
        KernelArgument::DevicePtr(run.dev_src),
        KernelArgument::DevicePtr(run.dev_dst),
        KernelArgument::I64(run.elements),
        KernelArgument::I64(stride),
    ];
    cuda.launch_raw_stream(
        function,
        [block_dim, 1, 1],
        [1, 1, 1],
        0,
        &arguments,
        run.stream as *mut c_void,
    )?;
    cuda.copy_d2h_async(
        run.pinned_dst as *mut u8,
        run.dev_dst,
        run.bytes,
        run.stream as *mut c_void,
    )?;
    Ok(())
}

fn start_locked(
    state: &mut State,
    image: &[u8],
    src: *const i64,
    elements: usize,
) -> Result<i64, SysError> {
    let State { cuda, kernel, runs } = state;
    ensure_cuda(cuda)?;
    let cuda_ref = cuda
        .as_ref()
        .ok_or_else(|| SysError::new("hybrid_cuda", 22))?;
    let function = ensure_kernel(cuda_ref, kernel, image)?;
    let bytes = elements
        .checked_mul(ELEM_BYTES)
        .ok_or_else(|| SysError::new("hybrid_size", 22))?;
    let element_count = i64::try_from(elements).unwrap_or(0);
    let mut run = ActiveRun::empty(bytes, element_count);
    if let Err(error) = setup_gpu(cuda_ref, function, src, &mut run) {
        release(cuda_ref, &run);
        return Err(error);
    }
    let index = runs.iter().position(Option::is_none).unwrap_or(runs.len());
    if index == runs.len() {
        runs.push(Some(run));
    } else if let Some(slot) = runs.get_mut(index) {
        *slot = Some(run);
    }
    Ok(i64::try_from(index).unwrap_or(0).saturating_add(1))
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_rt_hybrid_start(
    ptx: *const u8,
    ptx_len: i64,
    src: *mut i64,
    dst: *mut i64,
    gpu_count: i64,
) -> i64 {
    if ptx.is_null() || ptx_len <= 0 || src.is_null() || dst.is_null() || gpu_count <= 0 {
        return -1;
    }
    let Ok(len) = usize::try_from(ptx_len) else {
        return -1;
    };
    let Ok(elements) = usize::try_from(gpu_count) else {
        return -1;
    };
    let image = unsafe { std::slice::from_raw_parts(ptx, len) };
    let Some(mut guard) = lock_state() else {
        return -1;
    };
    let outcome = start_locked(&mut guard, image, src.cast_const(), elements).unwrap_or(-1);
    if trace_enabled() {
        eprintln!("hybrid start elements={elements} handle={outcome}");
    }
    outcome
}

#[unsafe(no_mangle)]
pub extern "C" fn bpc_rt_hybrid_finish(handle: i64, dst: *mut i64) -> i64 {
    if handle <= 0 {
        return 0;
    }
    let Ok(index) = usize::try_from(handle.saturating_sub(1)) else {
        return -1;
    };
    let Some(mut guard) = lock_state() else {
        return -1;
    };
    let State { cuda, runs, .. } = &mut *guard;
    let Some(cuda) = cuda.as_ref() else {
        return -1;
    };
    let run = runs.get_mut(index).and_then(Option::take);
    let Some(run) = run else {
        return 0;
    };
    let synced = cuda.stream_synchronize(run.stream as *mut c_void);
    if synced.is_ok() && !dst.is_null() {
        unsafe {
            ptr::copy_nonoverlapping(run.pinned_dst as *const u8, dst.cast::<u8>(), run.bytes);
        }
    }
    release(cuda, &run);
    if trace_enabled() {
        eprintln!(
            "hybrid finish handle={handle} bytes={} synced={}",
            run.bytes,
            synced.is_ok()
        );
    }
    if synced.is_ok() { 0 } else { -1 }
}
