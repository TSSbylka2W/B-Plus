pub const MICRO_CPU_BATCH: usize = 4;
pub const MICRO_GPU_BATCH: usize = 64;

pub fn gpu_ready(attention: bool, layers: usize, neurons: usize, vocab: usize) -> bool {
    attention && layers >= 4 && neurons == vocab && neurons > 0
}

pub fn width(requested: usize, gpu: bool) -> usize {
    if gpu {
        requested.clamp(64, 128)
    } else {
        requested.clamp(1, 16)
    }
}
