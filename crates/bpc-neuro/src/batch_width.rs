pub const MICRO_CPU_BATCH: usize = 4;
pub const MICRO_GPU_BATCH: usize = 256;
pub const MICRO_VERIFY_TOP: usize = 4;
pub const FAST_BATCH: usize = 64;

pub fn fast_pass_width(requested: usize, gpu: bool) -> usize {
    if gpu {
        requested.clamp(1, FAST_BATCH / 2)
    } else {
        requested.clamp(1, 16)
    }
}

pub fn gpu_ready(attention: bool, layers: usize, neurons: usize, vocab: usize) -> bool {
    attention && layers >= 4 && neurons == vocab && neurons > 0
}

pub fn micro_width(gpu: bool) -> usize {
    if gpu {
        MICRO_GPU_BATCH
    } else {
        MICRO_CPU_BATCH
    }
}

pub fn width(requested: usize, gpu: bool) -> usize {
    if gpu {
        requested.clamp(256, 512)
    } else {
        requested.clamp(1, 16)
    }
}

#[cfg(test)]
mod tests {
    use super::{MICRO_CPU_BATCH, MICRO_GPU_BATCH, MICRO_VERIFY_TOP, micro_width, width};

    #[test]
    fn clamps_gpu_and_cpu_batch_widths() {
        assert_eq!(width(128, true), 256);
        assert_eq!(width(256, true), 256);
        assert_eq!(width(512, true), 512);
        assert_eq!(width(1024, true), 512);
        assert_eq!(width(16, true), 256);
        assert_eq!(width(128, false), 16);
        assert_eq!(width(4, false), 4);
        assert_eq!(width(0, false), 1);
    }

    #[test]
    fn keeps_micro_steps_narrow() {
        assert_eq!(micro_width(true), 256);
        assert_eq!(micro_width(false), 4);
        assert_eq!(MICRO_GPU_BATCH, 256);
        assert_eq!(MICRO_CPU_BATCH, 4);
        assert_eq!(MICRO_VERIFY_TOP, 4);
    }
}
